//! Typed, nonrecursive let program. Only selected native transformations can
//! inhabit a block. Neither script comments nor intermediate rows are persisted.
use super::*;
use std::collections::HashMap;
const INPUT: &str = "CurrentTable";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Program {
    blocks: Vec<Block>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Block {
    name: String,
    base: String,
    steps: Vec<Step>,
}

impl Block {
    fn operands(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.base.as_str())
            .chain(self.steps.iter().filter_map(cross::operation_source))
    }
}
fn rename_operand(step: &mut Step, mut change: impl FnMut(&mut String)) {
    if let Step::Transform(Transform::Relate(
        cross::Relate::Join { table, .. } | cross::Relate::Append { table },
    )) = step
    {
        change(table);
    }
}
impl Program {
    pub(in super::super) fn count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| b.steps.len())
            .sum::<usize>()
            .max(1)
    }
    pub(in super::super) fn references(&self) -> Vec<&str> {
        let mut known = HashSet::from([INPUT]);
        let mut names = vec![];
        for b in &self.blocks {
            names.extend(b.operands().filter(|n| !known.contains(n)));
            known.insert(b.name.as_str());
        }
        names
    }
    pub(in super::super) fn rename(&mut self, old: &str, new: &str) {
        if !self.references().contains(&old) {
            return;
        }
        // Keep bindings distinct from newly renamed report tables.
        let mut used: HashSet<_> = self.blocks.iter().map(|b| b.name.clone()).collect();
        used.extend(self.references().into_iter().map(str::to_owned));
        let mut variant = new.to_owned();
        while used.contains(&variant) {
            variant.push('_');
        }
        let mut shadows_old = false;
        let mut shadows_new = false;
        for block in &mut self.blocks {
            let rewrite = |n: &mut String| {
                if !shadows_old && n == old {
                    *n = new.into();
                } else if shadows_new && n == new {
                    n.clone_from(&variant);
                }
            };
            rewrite(&mut block.base);
            for s in &mut block.steps {
                rename_operand(s, rewrite);
            }
            if block.name == new {
                block.name.clone_from(&variant);
                shadows_new = true;
            }
            if block.name == old {
                shadows_old = true;
            }
        }
    }
    fn last_uses(&self) -> Res<HashMap<&str, usize>> {
        let bad = || {
            tr("Ungültige Verzweigung. Jeder benannte Schritt muss vorher definiert und später verwendet werden.","Invalid branch. Define each named step before use and use every named step.").to_owned()
        };
        if self.blocks.is_empty() || self.blocks.len() > MAX_STEPS + 1 || self.count() > MAX_STEPS {
            return Err(limit().into());
        }
        let mut names = HashMap::from([(INPUT, 0usize)]);
        let mut last = HashMap::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if b.name.is_empty() != (i + 1 == self.blocks.len())
                || b.name.len() > 4096
                || b.base.is_empty()
                || b.base.len() > 4096
                || b.steps
                    .iter()
                    .any(|s| matches!(s, Step::Transform(Transform::Let(_))))
            {
                return Err(bad());
            }
            if !b.name.is_empty() && names.insert(&b.name, i + 1).is_some() {
                return Err(bad());
            }
        }
        for (i, b) in self.blocks.iter().enumerate() {
            for name in b.operands() {
                if let Some(&j) = names.get(name) {
                    if j > i {
                        return Err(format!("{name} · {}", bad()));
                    }
                    last.insert(name, i);
                }
            }
        }
        for name in names.keys() {
            if !last.contains_key(name) {
                return Err(format!("{name} · {}", bad()));
            }
        }
        Ok(last)
    }
    pub(in super::super) fn title(&self) -> String {
        format!(
            "{} · {}",
            tr("Verzweigte Abfrage", "Branched query"),
            self.blocks.len().saturating_sub(1)
        )
    }
    pub(in super::super) fn apply(
        &self,
        t: &mut Table,
        formulas: &mut Formulas,
        scope: Scope<'_>,
    ) -> Res<()> {
        let last = self.last_uses()?;
        let title = t.name.clone();
        let initial = Arc::new(std::mem::take(t));
        let mut locals = HashMap::from([(INPUT.to_owned(), (initial, std::mem::take(formulas)))]);
        for (i, b) in self.blocks.iter().enumerate() {
            let name = if b.name.is_empty() { "in" } else { &b.name };
            let (mut value, mut calc) = if let Some(source) = locals.get(&b.base) {
                source.clone()
            } else {
                let raw = scope.get(&b.base)?;
                if scope.schema {
                    (
                        Arc::new(Table {
                            columns: raw.columns.clone(),
                            ..Default::default()
                        }),
                        vec![],
                    )
                } else {
                    (raw.clone(), vec![])
                }
            };
            if last.get(b.base.as_str()) == Some(&i)
                && !b
                    .steps
                    .iter()
                    .any(|s| cross::operation_source(s) == Some(&b.base))
            {
                locals.remove(&b.base);
            }
            for step in &b.steps {
                let context = Scope {
                    locals: Some(&locals),
                    ..scope
                };
                step.apply(Arc::make_mut(&mut value), &mut calc, context)
                    .map_err(|e| format!("{name} · {e}"))?;
            }
            if b.name.is_empty() {
                *t = Arc::unwrap_or_clone(value);
                t.name = title;
                *formulas = calc;
                return Ok(());
            }
            locals.retain(|n, _| last.get(n.as_str()).is_some_and(|&j| j > i));
            locals.insert(b.name.clone(), (value, calc));
            // Count distinct live allocations, including shared aliases only once.
            let mut seen = HashSet::new();
            let (mut cells, mut bytes) = (0usize, 0usize);
            for (v, _) in locals.values() {
                if seen.insert(Arc::as_ptr(v)) {
                    cells = cells.saturating_add(v.columns.len().saturating_mul(v.rows.len()));
                    bytes = bytes
                        .saturating_add(v.rows.iter().flatten().map(String::len).sum::<usize>());
                }
            }
            if cells > 8_000_000 || bytes > 2 * MAX_EXTRA {
                return Err(tr(
                    "Zu viele gleichzeitige Zwischenergebnisse. Die Abfrage aufteilen.",
                    "Too many live intermediate results. Split the query.",
                )
                .into());
            }
        }
        Err(limit().into())
    }
    pub(super) fn write(&self, out: &mut String, prev: &mut String, used: &mut HashSet<String>) {
        let mut aliases = HashMap::from([(INPUT.to_owned(), prev.clone())]);
        for b in &self.blocks {
            let mut base = aliases
                .get(&b.base)
                .cloned()
                .unwrap_or_else(|| b.base.clone());
            for (i, s) in b.steps.iter().enumerate() {
                let next = unique_binding(
                    if i + 1 == b.steps.len() && !b.name.is_empty() {
                        &b.name
                    } else {
                        "Step"
                    },
                    used,
                );
                let mut op = s.clone();
                rename_operand(&mut op, |n| {
                    if let Some(alias) = aliases.get(n) {
                        n.clone_from(alias);
                    }
                });
                let expr = render(&op, &format!("#{}", quote(&base)));
                out.push_str(&format!(",\n    #{} = {expr}", quote(&next)));
                base = next;
            }
            if !b.name.is_empty() {
                aliases.insert(b.name.clone(), base);
            } else {
                *prev = base;
            }
        }
    }
}
pub(super) fn unique_binding(preferred: &str, used: &mut HashSet<String>) -> String {
    let mut name = preferred.to_owned();
    let mut n = 1;
    while !used.insert(name.clone()) {
        name = format!("{preferred} {n}");
        n += 1;
    }
    name
}

impl Parser {
    pub(super) fn script(mut self) -> Res<Vec<Step>> {
        let mut bounds = vec![];
        let mut prev = INPUT.to_owned();
        let mut names = HashSet::from([prev.clone()]);
        let mut branched = false;
        let has_let = self.take("let");
        let mut more = has_let;
        let mut owner = String::new();
        loop {
            let label = if more {
                let n = self.name()?;
                if !names.insert(n.clone()) {
                    return Err(
                        self.err(tr("Schrittname doppelt vergeben.", "Duplicate step name."))
                    );
                }
                self.expect("=")?;
                n
            } else {
                String::new()
            };
            let start = self.steps.len();
            let before_fusion = self.fused.len();
            self.block_start = start;
            self.pipeline(&prev, 0).map_err(|e| {
                if label.is_empty() {
                    e
                } else {
                    format!("{label} · {e}")
                }
            })?;
            let base = std::mem::take(&mut self.base);
            // An alias or another branch must not silently attach an expansion
            // to a table operation belonging to a different source.
            let fused_here = before_fusion != self.fused.len();
            if self.fused.contains(&base) && (base != prev || owner != base) {
                return Err(self.err(tr(
                    "Diesen Schritt direkt nach seinem Ursprung verwenden.",
                    "This step must immediately follow its source.",
                )));
            }
            if fused_here || self.steps.len() > start {
                owner.clone_from(&label);
            }
            branched |= base != prev
                || self.steps[start..]
                    .iter()
                    .filter_map(cross::operation_source)
                    .any(|n| names.contains(n));
            bounds.push((label.clone(), base, self.steps.len()));
            if bounds.len() > MAX_STEPS + 1 {
                return Err(self.err(limit()));
            }
            if !more {
                break;
            }
            prev = label;
            more = self.take(",");
            if !more {
                self.expect("in")?;
            }
        }
        if self.pos != self.tokens.len() {
            return Err(self.err(tr(
                "Unerwarteter Text am Ende der Abfrage.",
                "Unexpected text after the query.",
            )));
        }
        self.check_expansions()?;
        if !branched {
            return Ok(self.steps);
        }
        let mut steps = self.steps.into_iter();
        let mut offset = 0;
        let mut blocks = Vec::new();
        for (name, base, end) in bounds {
            let values = steps.by_ref().take(end - offset).collect();
            offset = end;
            blocks.push(Block {
                name,
                base,
                steps: values,
            });
        }
        for name in &self.fused {
            if blocks
                .iter()
                .flat_map(Block::operands)
                .filter(|n| n == name)
                .count()
                != 1
            {
                return Err(tr(
                    "Fehlerbehandlung oder Erweiterung direkt in den Zweig einbetten.",
                    "Nest the error handler or expansion directly in its branch.",
                )
                .into());
            }
        }
        let program = Program { blocks };
        program.last_uses()?;
        Ok(vec![Step::Transform(Transform::Let(program))])
    }
}
