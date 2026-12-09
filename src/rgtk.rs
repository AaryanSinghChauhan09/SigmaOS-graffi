//! Graffi R/GTK GUI model: R expression parsing (function calls,
//! lists, symbols) and GTK widget property/event model.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

// ---------- R expressions ----------

/// R expression AST (subset: calls, symbols, strings, numbers,
/// lists).
#[derive(Debug, Clone, PartialEq)]
pub enum RExpr {
    Symbol(String),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Call {
        func: Box<RExpr>,
        args: Vec<RExpr>,
        named: Vec<(String, RExpr)>,
    },
    List(Vec<RExpr>),
}

/// Tokenizer for R-ish syntax.
fn tokenize_r(src: &str) -> Vec<String> {
    let mut toks = Vec::new();
    let mut cur = String::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
            }
            '(' | ')' | '[' | ']' | '{' | '}' | ',' => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
                toks.push(c.to_string());
            }
            '"' | '\'' => {
                if !cur.is_empty() {
                    toks.push(std::mem::take(&mut cur));
                }
                let quote = c;
                let mut s = String::new();
                while let Some(c2) = chars.next() {
                    if c2 == quote {
                        break;
                    }
                    if c2 == '\\' {
                        if let Some(e) = chars.next() {
                            s.push(match e {
                                'n' => '\n',
                                't' => '\t',
                                _ => e,
                            });
                        }
                    } else {
                        s.push(c2);
                    }
                }
                toks.push(format!("\"{s}\""));
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    toks
}

/// Parse an R expression string (one expression, no top-level `;`).
pub fn parse_r(src: &str) -> Option<RExpr> {
    let toks = tokenize_r(src);
    let mut p = RP { toks, i: 0 };
    let e = p.expr()?;
    Some(e)
}

struct RP {
    toks: Vec<String>,
    i: usize,
}

impl RP {
    fn peek(&self) -> Option<&str> {
        self.toks.get(self.i).map(String::as_str)
    }
    fn next(&mut self) -> Option<String> {
        let t = self.toks.get(self.i).cloned();
        if t.is_some() {
            self.i += 1;
        }
        t
    }
    fn expr(&mut self) -> Option<RExpr> {
        let t = self.next()?;
        match t.as_str() {
            "(" => {
                // could be call args continuation or grouping
                // handled by caller; treat as list
                let mut items = Vec::new();
                loop {
                    match self.peek() {
                        Some(")") => {
                            self.next();
                            break;
                        }
                        Some(",") => {
                            self.next();
                        }
                        None => break,
                        _ => items.push(self.expr()?),
                    }
                }
                Some(RExpr::List(items))
            }
            "[" => {
                let mut items = Vec::new();
                loop {
                    match self.peek() {
                        Some("]") => {
                            self.next();
                            break;
                        }
                        Some(",") => {
                            self.next();
                        }
                        None => break,
                        _ => items.push(self.expr()?),
                    }
                }
                Some(RExpr::List(items))
            }
            "{" => {
                let mut items = Vec::new();
                loop {
                    match self.peek() {
                        Some("}") => {
                            self.next();
                            break;
                        }
                        Some(";") | Some(",") => {
                            self.next();
                        }
                        None => break,
                        _ => items.push(self.expr()?),
                    }
                }
                Some(RExpr::List(items))
            }
            "TRUE" | "True" | "true" => Some(RExpr::Bool(true)),
            "FALSE" | "False" | "false" => Some(RExpr::Bool(false)),
            "NULL" | "null" => Some(RExpr::Null),
            "NA" | "NaN" | "Inf" | "-Inf" => Some(RExpr::Num(f64::NAN)),
            _ => {
                if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
                    return Some(RExpr::Str(t[1..t.len() - 1].to_string()));
                }
                if let Ok(n) = t.parse::<f64>() {
                    return Some(RExpr::Num(n));
                }
                // function call? lookahead: next token "("
                if self.peek() == Some("(") {
                    self.next(); // consume (
                    let mut args = Vec::new();
                    let mut named = Vec::new();
                    loop {
                        match self.peek() {
                            Some(")") => {
                                self.next();
                                break;
                            }
                            Some(",") => {
                                self.next();
                            }
                            None => break,
                            _ => {
                                // named arg: SYMBOL = expr  (token "=" alone)
                                if let Some(sym) = self.peek() {
                                    if is_symbol(sym)
                                        && self.toks.get(self.i + 1).map(String::as_str)
                                            == Some("=")
                                    {
                                        let name = self.next().unwrap();
                                        self.next(); // =
                                        let val = self.expr()?;
                                        named.push((name, val));
                                        continue;
                                    }
                                }
                                args.push(self.expr()?);
                            }
                        }
                    }
                    return Some(RExpr::Call {
                        func: Box::new(RExpr::Symbol(t)),
                        args,
                        named,
                    });
                }
                Some(RExpr::Symbol(t))
            }
        }
    }
}

fn is_symbol(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '.' || c == '_')
        && !s.chars().next().unwrap().is_ascii_digit()
}

// ---------- GTK widget model ----------

/// GTK widget classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GtkClass {
    Window,
    Box_,
    Button,
    Label,
    Entry,
    TextView,
    Frame,
    Notebook,
    TreeView,
    ListBox,
    ComboBox,
    Scale,
    CheckButton,
    RadioButton,
    Menu,
    Toolbar,
    Statusbar,
    Dialog,
    Unknown,
}

impl GtkClass {
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "gtkwindow" | "window" => Self::Window,
            "gtkbox" | "box" | "hbox" | "vbox" => Self::Box_,
            "gtkbutton" | "button" => Self::Button,
            "gtklabel" | "label" => Self::Label,
            "gtkentry" | "entry" => Self::Entry,
            "gtktextview" | "textview" => Self::TextView,
            "gtkframe" | "frame" => Self::Frame,
            "gtknotebook" | "notebook" => Self::Notebook,
            "gtktreeview" | "treeview" => Self::TreeView,
            "gtklistbox" | "listbox" => Self::ListBox,
            "gtkcombobox" | "combobox" => Self::ComboBox,
            "gtkscale" | "scale" => Self::Scale,
            "gtkcheckbutton" | "checkbutton" => Self::CheckButton,
            "gtkradiobutton" | "radiobutton" => Self::RadioButton,
            "gtkmenu" | "menu" => Self::Menu,
            "gtktoolbar" | "toolbar" => Self::Toolbar,
            "gtkstatusbar" | "statusbar" => Self::Statusbar,
            "gtkdialog" | "dialog" => Self::Dialog,
            _ => Self::Unknown,
        }
    }
}

/// A GTK widget.
#[derive(Debug, Clone)]
pub struct Widget {
    pub name: String,
    pub class: GtkClass,
    /// Properties set via gtk*Set* calls.
    pub props: BTreeMap<String, String>,
    /// Signal handlers: signal → R function name.
    pub signals: BTreeMap<String, String>,
    /// Children added via gtkBoxPack / gtkContainerAdd.
    pub children: Vec<String>,
    pub parent: Option<String>,
}

/// The whole GTK UI description.
#[derive(Debug, Default)]
pub struct Ui {
    pub widgets: BTreeMap<String, Widget>,
    pub main_window: Option<String>,
}

impl Ui {
    pub fn get(&self, name: &str) -> Option<&Widget> {
        self.widgets.get(name)
    }
}

/// Process an R script line that mutates the UI model.
/// Handles `w <- gtkWindow(...)`, `gtkButtonNewWithLabel("x")`,
/// `gtkBoxPackStart(box, w, ...)`, `gSignalConnect(w, "clicked", f)`.
pub fn apply_line(ui: &mut Ui, line: &str) {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return;
    }
    // gSignalConnect(widget, "signal", handler, ...)
    if line.starts_with("gSignalConnect") {
        if let Some(args) = call_args(line) {
            if args.len() >= 3 {
                let w = args[0].trim().to_string();
                let sig = args[1].trim().trim_matches('"').to_string();
                let handler = args[2].trim().to_string();
                if let Some(wd) = ui.widgets.get_mut(&w) {
                    wd.signals.insert(sig, handler);
                }
            }
        }
        return;
    }
    // gtk*New* constructors → register widget var
    // pattern: VAR <- gtkClassNew...("args")  OR bare gtkClassNew()
    let (var, ctor) = if let Some(arrow) = line.find("<-") {
        (
            line[..arrow].trim().to_string(),
            line[arrow + 2..].trim().to_string(),
        )
    } else {
        // statement: gtkFoo() result discarded — still may create widget
        (String::new(), line.to_string())
    };
    if let Some((class, args)) = parse_gtk_ctor(&ctor) {
        let name = if var.is_empty() {
            // auto-name
            format!("widget{}", ui.widgets.len())
        } else {
            var
        };
        let mut w = Widget {
            name: name.clone(),
            class,
            props: BTreeMap::new(),
            signals: BTreeMap::new(),
            children: Vec::new(),
            parent: None,
        };
        // first string arg often becomes label/title
        if let Some(label) = args.iter().find_map(|a| {
            a.strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .map(|s| s.to_string())
        }) {
            w.props.insert("label".into(), label);
        }
        if class == GtkClass::Window {
            ui.main_window = Some(name.clone());
        }
        ui.widgets.insert(name, w);
        return;
    }
    // gtkBoxPackStart(box, child, ...) / gtkContainerAdd(parent, child)
    if line.starts_with("gtkBoxPackStart")
        || line.starts_with("gtkBoxPackEnd")
        || line.starts_with("gtkContainerAdd")
    {
        if let Some(args) = call_args(line) {
            if args.len() >= 2 {
                let parent = args[0].trim().to_string();
                let child = args[1].trim().to_string();
                if let Some(pw) = ui.widgets.get_mut(&parent) {
                    pw.children.push(child.clone());
                }
                if let Some(cw) = ui.widgets.get_mut(&child) {
                    cw.parent = Some(parent);
                }
            }
        }
    }
    // gtk*Set*Prop(widget, value) → record prop
    if let Some((prop, wname, val)) = parse_setter(line) {
        if let Some(wd) = ui.widgets.get_mut(&wname) {
            wd.props.insert(prop, val);
        }
    }
}

/// Extract args of `func(a, b, c)` → vec of raw arg strings.
fn call_args(line: &str) -> Option<Vec<String>> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    if close <= open {
        return None;
    }
    Some(
        line[open + 1..close]
            .split(',')
            .map(|s| s.trim().to_string())
            .collect(),
    )
}

/// Parse `gtkClassNewWithXxx(args)` → (GtkClass, args).
fn parse_gtk_ctor(expr: &str) -> Option<(GtkClass, Vec<String>)> {
    let open = expr.find('(')?;
    let name = &expr[..open];
    // ctor name like gtkButtonNewWithLabel / gtk_window_new
    let lower = name.to_lowercase();
    if !(lower.contains("new") || lower.ends_with("_new")) {
        return None;
    }
    let class = if lower.contains("window") {
        GtkClass::Window
    } else if lower.contains("button") && lower.contains("check") {
        GtkClass::CheckButton
    } else if lower.contains("button") && lower.contains("radio") {
        GtkClass::RadioButton
    } else if lower.contains("button") {
        GtkClass::Button
    } else if lower.contains("label") {
        GtkClass::Label
    } else if lower.contains("entry") {
        GtkClass::Entry
    } else if lower.contains("textview") || lower.contains("text") {
        GtkClass::TextView
    } else if lower.contains("box") {
        GtkClass::Box_
    } else if lower.contains("frame") {
        GtkClass::Frame
    } else if lower.contains("notebook") {
        GtkClass::Notebook
    } else if lower.contains("treeview") {
        GtkClass::TreeView
    } else if lower.contains("listbox") {
        GtkClass::ListBox
    } else if lower.contains("combobox") {
        GtkClass::ComboBox
    } else if lower.contains("scale") {
        GtkClass::Scale
    } else if lower.contains("menu") {
        GtkClass::Menu
    } else if lower.contains("toolbar") {
        GtkClass::Toolbar
    } else if lower.contains("statusbar") {
        GtkClass::Statusbar
    } else if lower.contains("dialog") {
        GtkClass::Dialog
    } else {
        return None;
    };
    let close = expr.rfind(')')?;
    let args = expr[open + 1..close]
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Some((class, args))
}

/// Parse `gtk_widget_set_prop(w, "val")` / `gtkLabelSetText(l, "x")`.
fn parse_setter(line: &str) -> Option<(String, String, String)> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    let fname = &line[..open];
    // extract prop name: gtkXxxSetYyy → yyy lowercased
    let prop = fname
        .split("Set")
        .nth(1)
        .map(|s| s.to_lowercase())
        .or_else(|| fname.rsplit("set_").next().map(|s| s.to_lowercase()))?;
    let args: Vec<&str> = line[open + 1..close].split(',').map(|s| s.trim()).collect();
    if args.len() < 2 {
        return None;
    }
    let val = args[1].trim().trim_matches('"').to_string();
    Some((prop, args[0].to_string(), val))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_r_expressions() {
        let e = parse_r("gtkButtonNewWithLabel(\"OK\")").unwrap();
        assert!(matches!(e, RExpr::Call { .. }));
        let l = parse_r("list(a = 1, b = \"x\")").unwrap();
        if let RExpr::Call { named, .. } = l {
            assert_eq!(named.len(), 2);
        } else {
            panic!("expected call");
        }
    }

    #[test]
    fn builds_gtk_ui() {
        let mut ui = Ui::default();
        apply_line(&mut ui, "win <- gtkWindow(\"My App\")");
        apply_line(&mut ui, "box <- gtkBoxNew(1)");
        apply_line(&mut ui, "gtkBoxPackStart(box, win, TRUE, TRUE, 0)"); // placeholder
        apply_line(&mut ui, "btn <- gtkButtonNewWithLabel(\"Click\")");
        apply_line(&mut ui, "gtkBoxPackStart(box, btn, FALSE, FALSE, 0)");
        apply_line(&mut ui, "gSignalConnect(btn, \"clicked\", on_click)");
        apply_line(&mut ui, "gtkLabelSetText(btn, \"New\")");
        assert_eq!(ui.main_window.as_deref(), Some("win"));
        assert_eq!(ui.widgets["btn"].class, GtkClass::Button);
        assert_eq!(ui.widgets["btn"].props["label"], "Click");
        assert_eq!(ui.widgets["btn"].signals["clicked"], "on_click");
        assert_eq!(ui.widgets["box"].children, vec!["btn".to_string()]);
        assert_eq!(ui.widgets["btn"].parent.as_deref(), Some("box"));
        assert_eq!(ui.widgets["btn"].props["text"], "New");
    }
}
