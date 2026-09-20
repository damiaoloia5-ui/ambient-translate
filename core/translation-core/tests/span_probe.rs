// Manual probe: print detect_spans output for unit-protection inputs.
// Not part of the test suite; run with
//   cargo test -p translation-core --lib span_probe -- --nocapture
// via the #[test] below.

#[cfg(test)]
mod span_probe {
    use translation_core::decision::protect::detect_spans;

    #[test]
    fn probe_unit_spans() {
        for s in [
            "Dual-core 2.0 GHz",
            "Quad-core 3.0 GHz",
            "4 GB RAM",
            "The clock runs at 2.0 GHz.",
            "at 25 °C",
            "every 90 days",
            "12 hours",
            "8 GB to 32 GB",
        ] {
            let spans = detect_spans(s);
            let rendered: Vec<String> = spans
                .iter()
                .map(|sp| {
                    format!(
                        "[{}]={:?}({})",
                        sp.start_byte, sp.original, sp.evidence
                    )
                })
                .collect();
            println!("{:?} -> {}", s, rendered.join(" "));
        }
    }
}
