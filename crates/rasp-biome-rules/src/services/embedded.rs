use biome_rowan::TokenText;

/// Stands in for Biome's service of the same name. Only whole script files are analyzed here,
/// so no other language of the same document can use a name.
pub struct EmbeddedService;

impl EmbeddedService {
    pub(crate) fn is_used_as_value(&self, _: TokenText) -> bool {
        false
    }
}
