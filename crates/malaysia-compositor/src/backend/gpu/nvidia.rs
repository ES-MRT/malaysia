use smithay::backend::renderer::gles::Capability;

pub fn capabilities(mut supported: Vec<Capability>) -> Vec<Capability> {
    supported.retain(|capability| *capability != Capability::Fencing);
    supported
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fence_of_each_texture_is_given_up() {
        assert_eq!(
            capabilities(vec![
                Capability::Blit,
                Capability::Fencing,
                Capability::ExportFence,
            ]),
            [Capability::Blit, Capability::ExportFence]
        );
    }
}
