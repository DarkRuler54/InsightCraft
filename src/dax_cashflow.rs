//! Dated cash flows. Rates are fractions and times are day counts over 365.
//! https://learn.microsoft.com/en-us/dax/xirr-function-dax
//! https://learn.microsoft.com/en-us/dax/xnpv-function-dax
use super::*;

struct Flow {
    years: f64,
    amount: f64,
}

impl Program<'_> {
    pub(super) fn cashflow<'b>(
        &'b self,
        op: &str,
        a: &'b [Node],
        rows: &[usize],
        vars: &mut Vec<Value<'b>>,
    ) -> Res<Value<'b>> {
        let guess = match a.get(3) {
            Some(n) => match self.eval(n, rows, None, vars)? {
                Value::Blank if op == "XIRR" => 0.1,
                x => x.numeric().ok_or_else(invalid)?,
            },
            None => 0.1,
        };
        let source = a[0].source().unwrap_or(self.current.get());
        let flows = self.in_table(source, rows, |r| {
            let records = self.materialize(&a[0], r, vars)?;
            let mut first = None;
            let mut flows = Vec::with_capacity(records.len());
            for record in &records {
                let amount = self.row_value(&a[1], record, vars)?;
                if amount.blank() {
                    continue;
                }
                let amount = amount.numeric().ok_or_else(invalid)?;
                let day = self
                    .row_value(&a[2], record, vars)?
                    .date()
                    .ok_or_else(invalid)?
                    .index("DAY");
                let start = *first.get_or_insert(day);
                flows.push(Flow {
                    amount,
                    years: f64::from(day - start) / 365.,
                });
            }
            Ok(flows)
        })?;
        let valid = guess > -1.
            && flows.iter().any(|f| f.amount < 0.)
            && flows.iter().any(|f| f.amount > 0.);
        if op == "XNPV" {
            if !valid {
                return Err(invalid());
            }
            let (npv, _, _) = self.present_value(&flows, guess.ln_1p())?;
            return if npv.is_finite() {
                Ok(Value::Number(npv))
            } else {
                Err(invalid())
            };
        }
        if valid && flows[0].amount != 0. && flows.iter().any(|f| f.years != 0. && f.amount != 0.) {
            if let Some(rate) = self.internal_rate(&flows, guess)? {
                return Ok(Value::Number(rate));
            }
        }
        if let Some(fallback) = a.get(4) {
            return self.eval(fallback, rows, None, vars);
        }
        Err(invalid())
    }
    // Work in log(1 + rate) to keep iterates inside the real domain.
    // The absolute sum gives a scale-independent convergence threshold.
    fn present_value(&self, flows: &[Flow], log_rate: f64) -> Res<(f64, f64, f64)> {
        self.charge(flows.len())?;
        let mut sum = 0.;
        let mut compensation = 0.;
        let mut derivative = 0.;
        let mut total = 0.;
        for f in flows {
            if f.amount == 0. {
                continue;
            }
            let value = f.amount * (-log_rate * f.years).exp();
            let corrected = value - compensation;
            let next = sum + corrected;
            compensation = (next - sum) - corrected;
            sum = next;
            derivative -= f.years * value;
            total += value.abs();
        }
        Ok((sum, derivative, total))
    }
    fn internal_rate(&self, flows: &[Flow], guess: f64) -> Res<Option<f64>> {
        let mut x = guess.ln_1p();
        let mut lower = None;
        let mut upper = None;
        for _ in 0..96 {
            let (v, d, total) = self.present_value(flows, x)?;
            if !total.is_finite() || !v.is_finite() {
                break;
            }
            if v.abs() <= total * 1e-12 && d != 0. {
                let rate = x.exp_m1();
                if rate.is_finite() && rate > -1. {
                    return Ok(Some(rate));
                }
                break;
            }
            if v < 0. {
                lower = Some(x)
            } else {
                upper = Some(x)
            }
            let step = v / d;
            let next = if let (Some(a), Some(b)) = (lower, upper) {
                let proposed = x - step;
                if proposed > a.min(b) && proposed < a.max(b) {
                    proposed
                } else {
                    (a + b) / 2.
                }
            } else if step.is_finite() {
                x - step.clamp(-2., 2.)
            } else {
                break;
            };
            if next == x {
                break;
            }
            x = next;
        }
        Ok(None)
    }
}
