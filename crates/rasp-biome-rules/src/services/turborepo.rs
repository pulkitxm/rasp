//! Service for checking environment variable declarations against Turborepo configuration.
//!
//! This module provides [`TurborepoServices`] which aggregates all applicable `turbo.json`
//! configurations (root and package-level) and enables lint rules to verify that environment
//! variables accessed in code are properly declared for Turborepo caching.

use std::sync::Arc;

use super::semantic::SemanticModelBuilderVisitor;
use biome_analyze::{
    AddVisitor, FromServices, Phase, Phases, QueryKey, Queryable, RuleKey, RuleMetadata,
    ServiceBag, ServicesDiagnostic, SyntaxVisitor,
};
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxNode};
use biome_package::TurboJson;
use biome_rowan::AstNode;

/// Holds all turbo.json(c) configurations that apply to a file.
///
/// In a Turborepo monorepo, environment variables can be declared in:
/// 1. The root `turbo.json` at the repository root
/// 2. A package-level `turbo.json` in the package directory
///
#[derive(Debug, Clone)]
pub struct TurborepoServices {
    /// All turbo.json configurations that apply to the current file,
    /// ordered from closest (package-level) to furthest (root).
    pub(crate) turborepo_configs: Vec<Arc<TurboJson>>,

    /// Semantic model for resolving bindings.
    model: SemanticModel,
}

impl TurborepoServices {
    /// Checks if the given environment variable is declared in any turbo.json.
    ///
    /// This method checks all turbo.json configurations that apply to the current file,
    /// including both the root turbo.json and any package-level turbo.json files.
    ///
    /// While Turborepo treats `globalEnv` and `globalPassThroughEnv` as root-only,
    /// task-level `env` and `passThroughEnv` can be declared in package-level turbo.json files.
    /// Therefore, we need to check all applicable configs.
    ///
    /// Returns `false` if no turbo.json configs exist or the env var is not declared in any of them.
    pub fn is_env_var_declared(&self, env_var: &str) -> bool {
        self.turborepo_configs
            .iter()
            .any(|config| config.is_env_var_declared(env_var))
    }

    /// Returns whether any turbo.json file was found for the current file.
    pub fn has_turborepo_config(&self) -> bool {
        !self.turborepo_configs.is_empty()
    }

    /// Returns a reference to the semantic model.
    pub fn model(&self) -> &SemanticModel {
        &self.model
    }
}

impl FromServices for TurborepoServices {
    fn from_services(
        rule_key: &RuleKey,
        _rule_metadata: &RuleMetadata,
        services: &ServiceBag,
    ) -> biome_diagnostics::Result<Self, ServicesDiagnostic> {
        let turborepo_configs: &Vec<Arc<TurboJson>> = services
            .get_service()
            .ok_or_else(|| ServicesDiagnostic::new(rule_key.rule_name(), &["TurboJson"]))?;

        let model: &SemanticModel = services
            .get_service()
            .ok_or_else(|| ServicesDiagnostic::new(rule_key.rule_name(), &["SemanticModel"]))?;

        Ok(Self {
            turborepo_configs: turborepo_configs.clone(),
            model: model.clone(),
        })
    }
}

impl Phase for TurborepoServices {
    fn phase() -> Phases {
        Phases::Semantic
    }
}

/// Query type usable by lint rules **that use the turbo.json config** and matches on specific [AstNode] types.
/// Also provides access to the semantic model for resolving bindings.
#[derive(Clone)]
pub struct Turborepo<N>(pub N);

impl<N> Queryable for Turborepo<N>
where
    N: AstNode<Language = JsLanguage> + 'static,
{
    type Input = JsSyntaxNode;
    type Output = N;

    type Language = JsLanguage;
    type Services = TurborepoServices;

    fn build_visitor(analyzer: &mut impl AddVisitor<JsLanguage>, _: &AnyJsRoot) {
        analyzer.add_visitor(Phases::Syntax, || SemanticModelBuilderVisitor);
        analyzer.add_visitor(Phases::Semantic, SyntaxVisitor::default);
    }

    fn key() -> QueryKey<Self::Language> {
        QueryKey::Syntax(N::KIND_SET)
    }

    fn unwrap_match(_: &ServiceBag, node: &Self::Input) -> Self::Output {
        N::unwrap_cast(node.clone())
    }
}
