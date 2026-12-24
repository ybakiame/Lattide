#[derive(Clone, Copy, Debug, Default)]
pub struct Capabilities {
    pub opacity: bool,
    pub border: bool,
    pub backdrop: bool,
    pub dim: bool,
    pub motion: bool,
}
