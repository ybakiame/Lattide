//! Static checks use the same parser as nsh-bundler. Do this before lowering:
//! type-only and unused imports can disappear during TSX compilation.
use crate::{Diagnostic, Surface};
use lattide_config::MAX_WIDGET_SCRIPT_BYTES;
use oxc::{
    allocator::Allocator,
    ast::ast::{
        CallExpression, ExportDefaultDeclarationKind as DefaultKind, JSXAttributeItem,
        JSXAttributeName, JSXElementName, JSXOpeningElement, Statement, TSExternalModuleReference,
        TSImportType,
    },
    ast_visit::{Visit, walk},
    parser::Parser,
    span::{GetSpan, SourceType},
};

const COMPONENTS: &[&str] = &[
    "Row", "Column", "List", "Label", "Heading", "Button", "Divider", "Icon", "Progress",
];

pub fn compile(file: Surface, source: &str) -> Result<String, Diagnostic> {
    if source.len() > MAX_WIDGET_SCRIPT_BYTES {
        return Err(file.error("单个 TSX 文件不能超过 16 KiB"));
    }
    if source.trim().is_empty() {
        return Ok(String::new());
    }
    let at = |offset: usize, message: &str| {
        let prefix = &source[..source.floor_char_boundary(offset.min(source.len()))];
        let mut error = file.error(message);
        error.line += prefix.matches('\n').count();
        error.column += prefix
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .encode_utf16()
            .count();
        error
    };
    let arena = Allocator::default();
    let parsed = Parser::new(&arena, source, SourceType::tsx()).parse();
    if let Some(d) = parsed.diagnostics.first() {
        return Err(at(
            d.labels.first().map_or(0, |s| s.offset() as usize),
            &d.to_string(),
        ));
    }
    let record = &parsed.module_record;
    let import = record
        .requested_modules
        .values()
        .flatten()
        .map(|item| item.statement_span.start)
        .chain(record.dynamic_imports.iter().map(|item| item.span.start))
        .chain(record.import_metas.iter().map(|item| item.start))
        .min();
    if let Some(start) = import {
        return Err(at(start as usize, "组件不允许导入模块或使用 import.meta"));
    }
    let Some(export) = parsed.program.body.iter().find_map(|stmt| match stmt {
        Statement::ExportDefaultDeclaration(export) => Some(export),
        _ => None,
    }) else {
        return Err(file.error("需要 export default function Widget(ctx: WidgetContext)"));
    };
    let sync = match &export.declaration {
        DefaultKind::FunctionDeclaration(f) => !f.r#async && !f.generator && f.body.is_some(),
        DefaultKind::ArrowFunctionExpression(f) => !f.r#async,
        DefaultKind::Identifier(_) => true,
        _ => false,
    };
    if !sync {
        return Err(at(export.span.start as usize, "请默认导出同步组件函数"));
    }
    let mut check = StaticCheck::default();
    check.visit_program(&parsed.program);
    if let Some((start, message)) = check.error {
        return Err(at(start as usize, &message));
    }

    // Appending the private import keeps the source's line/column coordinates.
    let src = format!(
        "{source}\nimport {{ {} }} from \"nsh:rt\";",
        COMPONENTS.join(", ")
    );
    nsh_bundler::compile_module(file.filename(), &src, &[]).map_err(|message| {
        let mut error = file.error(message.trim().lines().next().unwrap_or("TSX 编译失败"));
        // NSH's framed diagnostics include [line:column] or [name:line:column].
        if let Some((_, location)) = message.split_once('[')
            && let Some((location, _)) = location.split_once(']')
        {
            let mut numbers = location.rsplit(':');
            error.column = numbers
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .max(1);
            error.line = numbers
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1)
                .max(1);
            // The bundler reports byte columns. NSH editors address UTF-16 units.
            if let Some(line) = source.lines().nth(error.line - 1) {
                let offset = line.floor_char_boundary((error.column - 1).min(line.len()));
                error.column = 1 + line[..offset].encode_utf16().count();
            }
        }
        error
    })
}

#[derive(Default)]
struct StaticCheck {
    error: Option<(u32, String)>,
}

impl<'a> Visit<'a> for StaticCheck {
    // TypeScript-specific imports do not always appear in the ECMAScript
    // module record. Reject them even when type erasure would hide them.
    fn visit_ts_import_type(&mut self, item: &TSImportType<'a>) {
        self.error
            .get_or_insert_with(|| (item.span.start, "组件不允许导入外部类型".into()));
    }
    fn visit_ts_external_module_reference(&mut self, item: &TSExternalModuleReference<'a>) {
        self.error
            .get_or_insert_with(|| (item.span.start, "组件不允许导入模块".into()));
    }
    fn visit_call_expression(&mut self, item: &CallExpression<'a>) {
        if item.callee.is_specific_id("require") {
            self.error
                .get_or_insert_with(|| (item.span.start, "组件不支持 require".into()));
            return;
        }
        walk::walk_call_expression(self, item);
    }

    fn visit_jsx_opening_element(&mut self, el: &JSXOpeningElement<'a>) {
        if let JSXElementName::IdentifierReference(id) = &el.name
            && matches!(id.name.as_str(), "If" | "Each")
            && self.error.is_none()
        {
            self.error = Some((id.span.start, "请使用条件表达式或数组 map 渲染组件".into()));
            return;
        }
        if let JSXElementName::IdentifierReference(id) = &el.name
            && COMPONENTS.contains(&id.name.as_str())
            && self.error.is_none()
        {
            let tag = id.name.as_str();
            let mut button_handler = false;
            for attr in &el.attributes {
                let JSXAttributeItem::Attribute(a) = attr else {
                    continue;
                };
                let JSXAttributeName::Identifier(name) = &a.name else {
                    continue;
                };
                let prop = name.name.as_str();
                let allowed = match prop {
                    "gap" | "radius" | "foreground" | "background" => true,
                    "children" => !matches!(tag, "Divider" | "Icon" | "Progress"),
                    "name" => tag == "Icon",
                    "value" => tag == "Progress",
                    "action" | "onPress" if tag == "Button" => {
                        if button_handler {
                            self.error =
                                Some((name.span.start, "Button 只能设置 action 或 onPress".into()));
                            return;
                        }
                        button_handler = true;
                        true
                    }
                    _ => false,
                };
                if !allowed {
                    self.error = Some((a.name.span().start, format!("{tag} 不支持 {prop} 属性")));
                    return;
                }
            }
        }
        walk::walk_jsx_opening_element(self, el);
    }
}
