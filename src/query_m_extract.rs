//! Expand lists/records directly from local text. All table-valued operations
//! are fused at compile time. No URI, file or other source can be evaluated.
use super::*;
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Extraction {
    source: String,
    dest: Option<String>,
    split: Option<String>,
    list: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    declared_list: Option<bool>,
    fields: Vec<String>,
    aliases: Vec<String>,
}
fn invalid() -> String {
    tr("Auf Text.Split oder Json.Document muss direkt die passende Listen- oder Felderweiterung folgen.","Follow Text.Split or Json.Document immediately with the corresponding list or record expansion.").into()
}
fn cell(v: &Value) -> Res<String> {
    match v {
        Value::String(s) if !s.contains('\0') => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(v) => Ok(v.to_string()),
        Value::Null => Ok(String::new()),
        _ => Err(invalid()),
    }
}
impl Extraction {
    fn dest(&self) -> &str {
        self.dest.as_deref().unwrap_or(&self.source)
    }
    pub(in super::super) fn title(&self) -> String {
        let text = if self.split.is_some() {
            tr("Text in Zeilen teilen", "Split text into rows")
        } else {
            tr("JSON erweitern", "Expand JSON")
        };
        format!("{} · {text}", self.source)
    }
    fn values(&self, element: &Value) -> Res<Vec<String>> {
        if self.fields.is_empty() {
            return Ok(vec![cell(element)?]);
        }
        if element.is_null() {
            return Ok(vec![String::new(); self.fields.len()]);
        }
        let object = element.as_object().ok_or_else(invalid)?;
        self.fields
            .iter()
            .map(|name| cell(object.get(name).unwrap_or(&Value::Null)))
            .collect()
    }
    pub(in super::super) fn apply(&self, t: &mut Table) -> Res<()> {
        if self
            .declared_list
            .is_some_and(|expected| self.list != expected)
            || !self.list && self.fields.is_empty()
            || self.fields.len() != self.aliases.len()
            || self.fields.len() > 1024
            || self.fields.iter().collect::<HashSet<_>>().len() != self.fields.len()
            || self
                .split
                .as_ref()
                .is_some_and(|s| s.is_empty() || !self.fields.is_empty())
        {
            return Err(invalid());
        }
        let src = index(t, &self.source)?;
        let mut columns = t.columns.clone();
        let pos = if let Some(name) = &self.dest {
            validate_new_column(t, name)?;
            columns.push(name.clone());
            columns.len() - 1
        } else {
            src
        };
        if !self.fields.is_empty() {
            columns.splice(pos..=pos, self.aliases.clone());
        }
        let mut out = cross::Output::new(columns)?;
        for (i, row) in t.rows.iter().enumerate() {
            let emit = |out: &mut cross::Output, values: Vec<String>| {
                let next = row[..pos]
                    .iter()
                    .cloned()
                    .chain(values)
                    .chain(row.iter().skip(pos + 1).cloned())
                    .collect();
                out.push(next)
            };
            let raw = &row[src];
            if let Some(delimiter) = &self.split {
                for part in raw.split(delimiter) {
                    emit(&mut out, vec![part.to_owned()])?;
                }
                continue;
            }
            let bad = || {
                format!("{} · {} {} · {}",self.source,tr("Zeile","Row"),i+1,tr("JSON-Zelle prüfen. Nur lokale Listen oder Objekte bis 256 KiB und einfache Ausgabewerte sind möglich.","Check JSON cell. Use local lists or objects up to 256 KiB and scalar output values."))
            };
            if raw.len() > MAX_BYTES {
                return Err(bad());
            }
            let json = if raw.is_empty() {
                Value::Null
            } else {
                serde_json::from_str::<Value>(raw).map_err(|_| bad())?
            };
            if self.list && !json.is_null() {
                let list = json.as_array().ok_or_else(bad)?;
                for item in list {
                    emit(&mut out, self.values(item).map_err(|_| bad())?)?;
                }
            } else {
                emit(&mut out, self.values(&json).map_err(|_| bad())?)?;
            }
        }
        out.finish(t);
        Ok(())
    }
    pub(super) fn render(&self, p: &str) -> String {
        let arg = if self.dest.is_some() {
            field_ref(&self.source)
        } else {
            "_".into()
        };
        let call = if let Some(sep) = &self.split {
            format!("Text.Split({arg}, {})", quote(sep))
        } else {
            format!("Json.Document({arg})")
        };
        let name = quote(self.dest());
        let kind = match self.declared_list {
            Some(true) => ", type list",
            Some(false) => ", type record",
            None => "",
        };
        let mut expr = if self.dest.is_some() {
            format!("Table.AddColumn({p}, {name}, each {call}{kind})")
        } else {
            format!("Table.TransformColumns({p}, {{{{{name}, each {call}{kind}}}}})")
        };
        if self.list {
            expr = format!("Table.ExpandListColumn({expr}, {name})");
        }
        if !self.fields.is_empty() {
            expr = format!(
                "Table.ExpandRecordColumn({expr}, {name}, {}, {})",
                names(&self.fields),
                names(&self.aliases)
            );
        }
        expr
    }
}
impl Parser {
    pub(super) fn extract_start(&self) -> bool {
        matches!(self.peek(), "Json.Document" | "Text.Split")
    }
    pub(super) fn extraction(
        &mut self,
        source: Option<String>,
        dest: Option<String>,
        each: bool,
    ) -> Res<()> {
        let split = self.take("Text.Split");
        if !split {
            self.expect("Json.Document")?;
        }
        if split && !each {
            return Err(invalid());
        }
        let mut separator = None;
        let field = if each {
            self.expect("(")?;
            let field = if let Some(source) = source {
                self.expect("_")?;
                source
            } else {
                self.field()?
            };
            if split {
                self.expect(",")?;
                separator = Some(self.text()?);
            }
            self.expect(")")?;
            field
        } else {
            source.ok_or_else(invalid)?
        };
        let mut declared_list = None;
        if self.take(",") {
            self.expect("type")?;
            self.take("nullable");
            if self.take("list") {
                declared_list = Some(true);
            } else if !split && self.take("record") {
                declared_list = Some(false);
            } else if !self.take("any") {
                return Err(invalid());
            }
        }
        self.extra(Transform::Extract(Extraction {
            source: field,
            dest,
            split: separator,
            list: false,
            declared_list,
            fields: vec![],
            aliases: vec![],
        }))
    }
    pub(super) fn expand_values(&mut self, f: &str) -> Res<()> {
        let name = self.text()?;
        let list = f == "Table.ExpandListColumn";
        let mut fields = Vec::new();
        let mut aliases = Vec::new();
        if !list {
            self.expect(",")?;
            fields = self.names()?;
            if fields.is_empty() {
                return Err(invalid());
            }
            aliases = if self.take(",") {
                self.names()?
            } else {
                fields.clone()
            };
        }
        if let Some(Step::Transform(Transform::Extract(job))) = self.steps.last_mut() {
            if job.dest() == name && job.fields.is_empty() && (!list || !job.list) {
                job.list |= list;
                job.fields = fields;
                job.aliases = aliases;
                return Ok(());
            }
        }
        Err(self.err(&invalid()))
    }
}
