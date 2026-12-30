use crate::project::{ENTRY, resolve};
use anyhow::{Result, ensure};
use oxc::{
    allocator::Allocator,
    ast::ast::{
        ExportDefaultDeclarationKind as DefaultKind, IdentifierReference, Statement,
        TSExternalModuleReference, TSImportType,
    },
    ast_visit::Visit,
    parser::Parser,
    span::SourceType,
};

#[derive(Default)]
struct Unsupported(bool);

impl<'a> Visit<'a> for Unsupported {
    fn visit_ts_external_module_reference(&mut self, _: &TSExternalModuleReference<'a>) {
        self.0 = true;
    }
    fn visit_ts_import_type(&mut self, _: &TSImportType<'a>) {
        self.0 = true;
    }
    fn visit_identifier_reference(&mut self, id: &IdentifierReference<'a>) {
        self.0 |= id.name == "require";
    }
}

pub fn imports(name: &str, src: &str) -> Result<Vec<String>> {
    let arena = Allocator::default();
    let ty = if name.ends_with(".tsx") {
        SourceType::tsx()
    } else {
        SourceType::ts()
    };
    let parsed = Parser::new(&arena, src, ty).parse();
    if let Some(err) = parsed.diagnostics.first() {
        let offset = err
            .labels
            .first()
            .map_or(0, |label| label.offset() as usize);
        let prefix = &src[..src.floor_char_boundary(offset.min(src.len()))];
        anyhow::bail!(
            "{}:{} {err}",
            prefix.matches('\n').count() + 1,
            prefix.rsplit('\n').next().unwrap().encode_utf16().count() + 1
        );
    }
    // NSH checks for the presence of a default export, but accepts values and
    // async functions. Check direct exports here. Bindings are checked at render.
    if name == ENTRY {
        for statement in &parsed.program.body {
            if let Statement::ExportDefaultDeclaration(export) = statement {
                let sync = match &export.declaration {
                    DefaultKind::FunctionDeclaration(f) => {
                        !f.r#async && !f.generator && f.body.is_some()
                    }
                    DefaultKind::ArrowFunctionExpression(f) => !f.r#async,
                    DefaultKind::Identifier(_) => true,
                    _ => false,
                };
                ensure!(sync, "入口需要默认导出同步组件函数");
            }
        }
    }
    let record = parsed.module_record;
    let mut unsupported = Unsupported::default();
    unsupported.visit_program(&parsed.program);
    ensure!(
        !unsupported.0 && record.dynamic_imports.is_empty() && record.import_metas.is_empty(),
        "只允许静态 ES 模块导入"
    );
    record
        .requested_modules
        .keys()
        .map(|spec| resolve(name, spec.as_str()))
        .collect()
}
