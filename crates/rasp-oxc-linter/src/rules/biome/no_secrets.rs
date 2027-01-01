use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoSecrets(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoSecretsConfig {
    /// How random a string must be to count as a secret. The default is 41.
    entropy_threshold: Option<u16>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow usage of sensitive data such as API keys and tokens.
    ///
    /// ### Why is this bad?
    ///
    /// This rule checks for high-entropy strings and matches common patterns
    /// for secrets, including AWS keys, Slack tokens, and private keys.
    /// It aims to help users identify immediate potential secret leaks in their codebase,
    /// especially for those who may not be aware of the risks associated with
    /// sensitive data exposure.
    ///
    /// ## Detected Secrets
    ///
    /// The following list contains the patterns we detect:
    ///
    /// - **JSON Web Token (JWT)**: Tokens in the format of `ey...`
    /// - **Base64-encoded JWT**: Base64-encoded JWT tokens with various parameters (alg, aud, iss, etc.)
    /// - **Slack Token**: Tokens such as `xox[baprs]-...`
    /// - **Slack Webhook URL**: URLs like `https://hooks.slack.com/services/...`
    /// - **GitHub Token**: GitHub tokens with lengths between 35-40 characters
    /// - **Twitter OAuth Token**: Twitter OAuth tokens with lengths between 35-44 characters
    /// - **Facebook OAuth Token**: Facebook OAuth tokens with possible lengths up to 42 characters
    /// - **Google OAuth Token**: Google OAuth tokens in the format `ya29...`
    /// - **AWS API Key**: Keys that begin with `AKIA` followed by 16 alphanumeric characters
    /// - **Passwords in URLs**: Passwords included in URL credentials (`protocol://user:pass@...`)
    /// - **Google Service Account**: JSON structure with the service-account identifier
    /// - **Twilio API Key**: API keys starting with `SK...` followed by 32 characters
    /// - **RSA Private Key**: Key blocks that start with `-----BEGIN RSA PRIVATE KEY-----`
    /// - **OpenSSH Private Key**: Key blocks that start with `-----BEGIN OPENSSH PRIVATE KEY-----`
    /// - **DSA Private Key**: Key blocks that start with `-----BEGIN DSA PRIVATE KEY-----`
    /// - **EC Private Key**: Key blocks that start with `-----BEGIN EC PRIVATE KEY-----`
    /// - **PGP Private Key Block**: Key blocks that start with `-----BEGIN PGP PRIVATE KEY BLOCK-----`
    ///
    /// ### Entropy Check
    ///
    /// In addition to detecting the above patterns, we also employ a **string entropy checker** to catch potential secrets based on their entropy (randomness). The entropy checker is configurable through the `entropyThreshold` option (see below), allowing customization of thresholds for string entropy to fine-tune detection and minimize false positives.
    ///
    /// ### Disclaimer
    ///
    /// While this rule helps with most common cases, it is not intended to handle all of them.
    /// Therefore, always review your code carefully and consider implementing additional security
    /// measures, such as automated secret scanning in your CI/CD and git pipeline.
    ///
    /// ### Recommendations
    ///
    /// Some recommended tools for more comprehensive secret detection include:
    /// - [SonarQube](https://www.sonarsource.com/products/sonarqube/downloads/): Clean Code scanning solution with a secret scanner (Community version).
    /// - [Gitleaks](https://github.com/gitleaks/gitleaks/): A mature secret scanning tool.
    /// - [Trufflehog](https://github.com/trufflesecurity/trufflehog): A tool for finding secrets in git history.
    /// - [Sensleak](https://github.com/crates-pro/sensleak-rs): A Rust-based solution for secret detection.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const secret = "AKIA1234567890EXAMPLE";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const nonSecret = "hello world";
    /// ```
    ///
    /// ### Options
    ///
    /// The rule supports the following option:
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "entropyThreshold": 41
    ///   }
    /// }
    /// ```
    ///
    /// ### `entropyThreshold`
    ///
    /// Sets the sensitivity threshold for the high‑entropy detection pass.
    /// The underlying algorithm computes an adjusted entropy score for string tokens; if the score
    /// exceeds `entropyThreshold / 10` (e.g. `41` => `4.1`), and the string does not match any known
    /// safe pattern, it is reported as a potential secret.
    ///
    /// Increase the value to reduce false positives (stricter: fewer strings flagged).
    /// Decrease the value to increase sensitivity (more strings flagged).
    ///
    /// > **Default:** `41`
    ///
    /// Example raising the threshold (fewer detections):
    /// ```json
    /// {
    ///   "options": {
    ///     "entropyThreshold": 50
    ///   }
    /// }
    /// ```
    NoSecrets,
    biome,
    nursery,
    config = NoSecretsConfig,
    version = "0.2.0",
    short_description = "Disallow usage of sensitive data such as API keys and tokens.",
);

impl Rule for NoSecrets {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noSecrets", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noSecrets", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
