pub fn is_unreachable(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|cause| cause.downcast_ref::<pass::muon::Error>().is_some())
}
