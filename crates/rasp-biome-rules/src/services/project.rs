use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use biome_analyze::{
    AddVisitor, FromServices, Phase, Phases, QueryKey, Queryable, RuleKey, RuleMetadata,
    ServiceBag, ServicesDiagnostic, SyntaxVisitor,
};
use biome_fs::OsFileSystem;
use biome_js_parser::JsParserOptions;
use biome_js_semantic::{SemanticModel, SemanticModelOptions, TsBindingReference, semantic_model};
use biome_js_syntax::{
    AnyJsExportClause, AnyJsExportDefaultDeclaration, AnyJsExpression, AnyJsModuleSource,
    AnyJsRoot, JsExport, JsLanguage, JsSyntaxNode, JsSyntaxToken,
};
use biome_jsdoc_comment::JsdocComment;
use biome_languages::JsFileSource;
use biome_package::{Manifest, PackageJson, TurboJson};
use biome_resolver::{ResolveOptions, ResolvedSpecifier, ResolverFsProxy, resolve_with_metadata};
use biome_rowan::{AstNode, AstSeparatedList};
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashMap;

const LARGEST_MODULE: u64 = 1024 * 1024;
const EXTENSIONS: &[&str] = &[
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "json", "node",
];
const EXTENSION_ALIASES: &[(&str, &[&str])] = &[
    ("js", &["ts", "tsx", "d.ts", "js", "jsx"]),
    ("mjs", &["mts", "d.mts", "mjs"]),
    ("cjs", &["cts", "d.cts", "cjs"]),
];

type Stamp = (u64, Option<SystemTime>);
type Modules = FxHashMap<Utf8PathBuf, (Stamp, Arc<Exports>)>;

static MODULES: LazyLock<Mutex<Modules>> = LazyLock::new(Mutex::default);

enum Export {
    Own(Option<JsdocComment>),
    From { specifier: Box<str>, name: Box<str> },
}

#[derive(Default)]
struct Exports {
    named: FxHashMap<Box<str>, Export>,
    everything_of: Vec<Box<str>>,
}

#[derive(Debug, Clone)]
pub struct Project {
    path: Utf8PathBuf,
}

impl Project {
    pub(crate) fn of(path: &Utf8Path) -> Self {
        let absolute = camino::absolute_utf8(path);
        Self {
            path: absolute.unwrap_or_else(|_| path.to_owned()),
        }
    }

    pub(crate) fn path(&self) -> &Utf8Path {
        &self.path
    }

    pub(crate) fn resolved(&self, specifier: &str) -> ResolvedSpecifier {
        resolved_from(&self.path, specifier)
    }

    pub(crate) fn has_module(path: &Utf8Path) -> bool {
        JsFileSource::try_from(path).is_ok() && path.is_file()
    }

    pub(crate) fn jsdoc_of_export(module: &Utf8Path, name: &str) -> Option<JsdocComment> {
        let mut seen = BTreeSet::from([module.to_owned()]);
        let mut open = vec![(module.to_owned(), Box::<str>::from(name))];
        while let Some((module, name)) = open.pop() {
            let Some(exports) = exports_of(&module) else {
                continue;
            };
            let next = match exports.named.get(&name) {
                Some(Export::Own(jsdoc)) => return jsdoc.clone(),
                Some(Export::From { specifier, name }) => vec![(specifier, name)],
                None => exports
                    .everything_of
                    .iter()
                    .map(|specifier| (specifier, &name))
                    .collect(),
            };
            for (specifier, name) in next {
                let target = resolved_from(&module, specifier);
                if let Some(target) = target.path().as_path()
                    && seen.insert(target.to_owned())
                {
                    open.push((target.to_owned(), name.clone()));
                }
            }
        }
        None
    }

    pub(crate) fn manifest(&self) -> Option<(Utf8PathBuf, Arc<PackageJson>)> {
        let disk = disk_at(&self.path);
        self.path
            .ancestors()
            .skip(1)
            .filter(|folder| folder.join("package.json").is_file())
            .find_map(|folder| {
                let manifest = disk.read_package_json_in_directory(folder).ok()?;
                Some((folder.to_owned(), Arc::new(manifest)))
            })
    }

    pub(crate) fn manifest_of(&self, package: &str) -> Option<PackageJson> {
        let disk = disk_at(&self.path);
        self.path
            .ancestors()
            .skip(1)
            .map(|folder| folder.join("node_modules"))
            .filter(|modules| !is_behind_a_link(modules, package))
            .map(|modules| modules.join(package))
            .filter(|folder| folder.join("package.json").is_file())
            .find_map(|folder| disk.read_package_json_in_directory(&folder).ok())
    }

    pub(crate) fn turborepo(&self) -> Vec<Arc<TurboJson>> {
        let disk = disk_at(&self.path);
        self.path
            .ancestors()
            .skip(1)
            .filter_map(|folder| {
                let path = ["turbo.json", "turbo.jsonc"]
                    .map(|name| folder.join(name))
                    .into_iter()
                    .find(|path| path.is_file())?;
                let (config, _) = TurboJson::read_manifest(&disk, &path).consume();
                config.map(Arc::new)
            })
            .collect()
    }
}

fn is_behind_a_link(modules: &Utf8Path, package: &str) -> bool {
    let manifest = modules.join(package).join("package.json");
    manifest
        .ancestors()
        .take_while(|path| path.starts_with(modules))
        .any(Utf8Path::is_symlink)
}

fn disk_at(path: &Utf8Path) -> OsFileSystem {
    OsFileSystem::new(path.parent().unwrap_or(path).to_owned())
}

fn resolved_from(module: &Utf8Path, specifier: &str) -> ResolvedSpecifier {
    let options = ResolveOptions {
        condition_names: &["types", "import", "default"],
        default_files: &["index"],
        extensions: EXTENSIONS,
        extension_aliases: EXTENSION_ALIASES,
        resolve_node_builtins: true,
        resolve_bun_builtins: true,
        resolve_types: true,
        ..Default::default()
    };
    let folder = module.parent().unwrap_or(module);
    resolve_with_metadata(specifier, folder, &disk_at(module), &options).into()
}

fn exports_of(module: &Utf8Path) -> Option<Arc<Exports>> {
    let about = std::fs::metadata(module).ok()?;
    if about.len() > LARGEST_MODULE {
        return None;
    }
    let stamp = (about.len(), about.modified().ok());
    let known = MODULES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(module)
        .filter(|(at, _)| *at == stamp)
        .map(|(_, exports)| Arc::clone(exports));
    if known.is_some() {
        return known;
    }
    let source = JsFileSource::try_from(module).ok()?;
    let text = std::fs::read_to_string(module).ok()?;
    let options = JsParserOptions::default().with_parse_class_parameter_decorators();
    let root = biome_js_parser::parse(&text, source, options).tree();
    let exports = Arc::new(exports_in(&root, source));
    _ = MODULES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(module.to_owned(), (stamp, Arc::clone(&exports)));
    Some(exports)
}

fn exports_in(root: &AnyJsRoot, source: JsFileSource) -> Exports {
    let model = semantic_model(root, SemanticModelOptions::from(&source));
    let mut exports = Exports::default();
    for binding in model.global_scope().bindings() {
        let clause = binding
            .syntax()
            .ancestors()
            .find_map(JsExport::cast)
            .and_then(|export| export.export_clause().ok());
        if let Some(
            AnyJsExportClause::AnyJsDeclarationClause(_)
            | AnyJsExportClause::TsExportDeclareClause(_),
        ) = clause
        {
            let name = text_of(binding.tree().name_token().ok());
            exports.add_own(&model, name.clone(), name);
        }
    }
    for export in root.syntax().descendants().filter_map(JsExport::cast) {
        if let Ok(clause) = export.export_clause() {
            exports.add(&model, &export, clause);
        }
    }
    exports
}

impl Exports {
    fn add(&mut self, model: &SemanticModel, export: &JsExport, clause: AnyJsExportClause) {
        match clause {
            AnyJsExportClause::JsExportNamedClause(clause) => {
                for specifier in clause.specifiers().iter().flatten() {
                    let local = specifier.local_name().and_then(|name| name.value_token());
                    let name = specifier.exported_name();
                    self.add_own(
                        model,
                        name.ok().map(|name| name.text().into()),
                        text_of(local.ok()),
                    );
                }
            }
            AnyJsExportClause::JsExportNamedFromClause(clause) => {
                let Some(from) = specifier_of(clause.source().ok()) else {
                    return;
                };
                for specifier in clause.specifiers().iter().flatten() {
                    let source = specifier.source_name().and_then(|n| n.inner_string_text());
                    let Ok(source) = source else {
                        continue;
                    };
                    let name = specifier
                        .export_as()
                        .and_then(|name| name.exported_name().ok())
                        .and_then(|name| name.inner_string_text().ok())
                        .unwrap_or_else(|| source.clone());
                    let export = Export::From {
                        specifier: from.clone(),
                        name: source.text().into(),
                    };
                    _ = self.named.insert(name.text().into(), export);
                }
            }
            AnyJsExportClause::JsExportFromClause(clause) => {
                if let Some(name) = clause.export_as() {
                    let name = name.exported_name().and_then(|n| n.inner_string_text());
                    let jsdoc = model.export_jsdoc(export.syntax().text_trimmed_range());
                    if let Ok(name) = name {
                        let own = Export::Own(jsdoc.cloned());
                        _ = self.named.insert(name.text().into(), own);
                    }
                } else {
                    self.everything_of
                        .extend(specifier_of(clause.source().ok()));
                }
            }
            AnyJsExportClause::JsExportDefaultExpressionClause(clause) => {
                self.add_default(model, name_of(clause.expression().ok()));
            }
            AnyJsExportClause::JsExportDefaultDeclarationClause(clause) => {
                let name = clause.declaration().ok().and_then(|it| declared_name(&it));
                self.add_default(model, name);
            }
            AnyJsExportClause::TsExportAssignmentClause(clause) => {
                if let Some(name) = name_of(clause.expression().ok()) {
                    self.add_members(model, &name);
                }
                self.add_default(model, None);
            }
            AnyJsExportClause::AnyJsDeclarationClause(_)
            | AnyJsExportClause::TsExportDeclareClause(_)
            | AnyJsExportClause::TsExportAsNamespaceClause(_) => {}
        }
    }

    fn add_own(&mut self, model: &SemanticModel, name: Option<Box<str>>, local: Option<Box<str>>) {
        let (Some(name), Some(local)) = (name, local) else {
            return;
        };
        let jsdoc = match model.global_scope().get_binding_reference(&*local) {
            None => return,
            Some(TsBindingReference::Merged { .. }) => None,
            Some(
                TsBindingReference::Type(id)
                | TsBindingReference::ValueType(id)
                | TsBindingReference::TypeAndValueType(id)
                | TsBindingReference::NamespaceAndValueType(id),
            ) => model
                .binding_by_id(id)
                .and_then(|binding| binding.jsdoc().cloned()),
        };
        _ = self.named.insert(name, Export::Own(jsdoc));
    }

    fn add_default(&mut self, model: &SemanticModel, local: Option<Box<str>>) {
        _ = self.named.insert("default".into(), Export::Own(None));
        self.add_own(model, Some("default".into()), local);
    }

    fn add_members(&mut self, model: &SemanticModel, name: &str) {
        let scope = model.global_scope();
        let is_namespace = scope
            .get_binding(name)
            .is_some_and(|binding| binding.declaration_kind().declares_namespace());
        if !is_namespace {
            return;
        }
        for binding in scope.children().flat_map(|scope| scope.bindings()) {
            if let Some(name) = text_of(binding.tree().name_token().ok()) {
                _ = self
                    .named
                    .entry(name)
                    .or_insert_with(|| Export::Own(binding.jsdoc().cloned()));
            }
        }
    }
}

fn text_of(token: Option<JsSyntaxToken>) -> Option<Box<str>> {
    Some(token?.text_trimmed().into())
}

fn specifier_of(source: Option<AnyJsModuleSource>) -> Option<Box<str>> {
    let text = source?.as_js_module_source()?.inner_string_text().ok()?;
    Some(text.text().into())
}

fn name_of(expression: Option<AnyJsExpression>) -> Option<Box<str>> {
    let name = expression?.as_js_identifier_expression()?.name().ok()?;
    text_of(name.value_token().ok())
}

fn declared_name(declaration: &AnyJsExportDefaultDeclaration) -> Option<Box<str>> {
    use AnyJsExportDefaultDeclaration as Declaration;
    let binding = match declaration {
        Declaration::JsClassExportDefaultDeclaration(class) => class.id(),
        Declaration::JsFunctionExportDefaultDeclaration(function) => function.id(),
        Declaration::TsDeclareFunctionExportDefaultDeclaration(function) => function.id(),
        Declaration::TsInterfaceDeclaration(interface) => {
            let name = interface.id().ok()?;
            return text_of(name.as_ts_identifier_binding()?.name_token().ok());
        }
    }?;
    text_of(binding.as_js_identifier_binding()?.name_token().ok())
}

pub struct ProjectServices(Project);

impl std::ops::Deref for ProjectServices {
    type Target = Project;

    fn deref(&self) -> &Project {
        &self.0
    }
}

impl FromServices for ProjectServices {
    fn from_services(
        rule: &RuleKey,
        _: &RuleMetadata,
        services: &ServiceBag,
    ) -> biome_diagnostics::Result<Self, ServicesDiagnostic> {
        let project: &Project = services
            .get_service()
            .ok_or_else(|| ServicesDiagnostic::new(rule.rule_name(), &["Project"]))?;
        Ok(Self(project.clone()))
    }
}

impl Phase for ProjectServices {
    fn phase() -> Phases {
        Phases::Syntax
    }
}

#[derive(Clone)]
pub struct InProject<N>(pub N);

impl<N> Queryable for InProject<N>
where
    N: AstNode<Language = JsLanguage> + 'static,
{
    type Input = JsSyntaxNode;
    type Output = N;

    type Language = JsLanguage;
    type Services = ProjectServices;

    fn build_visitor(analyzer: &mut impl AddVisitor<JsLanguage>, _: &AnyJsRoot) {
        analyzer.add_visitor(Phases::Syntax, SyntaxVisitor::default);
    }

    fn key() -> QueryKey<Self::Language> {
        QueryKey::Syntax(N::KIND_SET)
    }

    fn unwrap_match(_: &ServiceBag, node: &Self::Input) -> Self::Output {
        N::unwrap_cast(node.clone())
    }
}
