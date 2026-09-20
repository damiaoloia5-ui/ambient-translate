#!/usr/bin/env python3
"""Generate a 500+ segment large-page fixture for batch-scheduler E2E."""
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "tests/fixtures/web/pages/26_large_page.html"

TOPICS = [
    ("The History of Computing", "The first electronic computers were massive machines that filled entire rooms. They used vacuum tubes and consumed enormous amounts of electricity."),
    ("Modern Architecture", "Modern processors contain billions of transistors arranged in dense grids. Heat dissipation remains a primary design constraint."),
    ("Network Protocols", "The transmission control protocol established reliable ordered delivery. Later extensions added congestion control and flow shaping."),
    ("Storage Systems", "Solid state drives replaced rotating platters with flash memory cells. Wear leveling extends the lifetime of consumer devices."),
    ("Programming Languages", "High level languages abstract machine details behind portable semantics. Static analysis catches entire classes of defects before deployment."),
    ("Distributed Systems", "Consensus algorithms coordinate replicas despite partial failures. Leader election bounds the cost of reconfiguration."),
    ("Security Engineering", "Defense in depth layers independent controls so single failures stay contained. Threat models make assumptions explicit."),
    ("Human Interface", "Progressive disclosure keeps primary tasks visible while hiding advanced options. Feedback confirms every destructive action."),
]

parts = ["<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">",
         "<style>body{font:14px system-ui,sans-serif;max-width:800px;margin:20px auto;padding:0 20px;} section{margin:24px 0;} p{margin:8px 0;}</style>",
         "</head><body><h1>Large Page Benchmark</h1>"]
count = 0
i = 0
while count < 520:
    title, body = TOPICS[i % len(TOPICS)]
    parts.append(f"<section><h2>{title} Part {i}</h2>")
    for p in range(3):
        parts.append(f"<p>{body} Variant {i}-{p} of the generated corpus for pagination testing.</p>")
        count += 1
    parts.append("<p>Run <code>npm run check</code> to verify the <a href=\"https://example.com/docs\">https://example.com/docs</a> page.</p>")
    count += 1
    parts.append("</section>")
    i += 1
parts.append("</body></html>")
OUT.write_text("".join(parts), encoding="utf-8")
print(f"generated {OUT.name}: {count} text segments")
