#[derive(Clone, Debug)]
pub struct SourceLocations {
    line_starts: Vec<usize>,
}

impl SourceLocations {
    pub fn new(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut line_starts = vec![0];
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' || (*byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                line_starts.push(index + 1);
            }
        }
        Self { line_starts }
    }

    pub fn line(&self, position: usize) -> usize {
        self.line_starts.partition_point(|start| *start <= position)
    }

    pub fn column(&self, position: usize) -> usize {
        let index = self.line(position).saturating_sub(1);
        let start = self.line_starts.get(index).copied().unwrap_or_default();
        position - start + 1
    }
}
