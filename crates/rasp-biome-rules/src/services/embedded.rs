use biome_rowan::TokenText;

/// Stands in for Biome's service of the same name. Each script of a component is analyzed by
/// itself here, so the names that its markup uses are not known.
pub struct EmbeddedService;

impl EmbeddedService {
    pub(crate) fn is_used_as_value(&self, _: TokenText) -> bool {
        false
    }
}
