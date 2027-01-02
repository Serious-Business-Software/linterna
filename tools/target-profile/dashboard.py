"""Refresh the platform budget panel from a checked report."""
import json
import sys
from pathlib import Path

from bench import HERE, check

DOCS = HERE.parents[1] / "docs/performance"


def panel(data, limits):
    rows = []
    for name, title in [("playdate", "Playdate · emulator and PDX"), ("web", "Chrome · Wasm"),
                        ("ios_sim", "iOS · simulator"), ("ios", "iOS · build"),
                        ("android", "Android · build")]:
        for metric, cap in limits[name].items():
            value = data[name]["metrics"][metric]
            label = metric.replace("_", " ")
            ratio = value / cap if cap else 0
            rows.append(f'<tr><td>{title}</td><td>{label}</td><td>{value:,.0f}</td>'
                        f'<td>{cap:,}</td><td><meter value="{ratio}" max="1"></meter> {ratio:.1%}</td></tr>')
    return '''<section class="panel full" id="platforms"><div class="eyebrow">Drop Line · constrained targets</div>
<h2>Target budgets</h2><p>Eight Chrome and iOS simulator runs with 1,200 timed frames each. The Playdate recording covers 4,600 frames. Emulator instruction counts do not measure hardware time. Mobile build sizes cover arm64 probes. Physical device timings and energy remain unmeasured.</p>
<div class="scroll"><table><thead><tr><th>Target</th><th>Metric</th><th>Measured</th><th>Ceiling</th><th>Used</th></tr></thead><tbody>''' + "".join(rows) + '''</tbody></table></div>
<p>Live bytes are sampled after each frame. Web growth includes startup. Timing values are medians of run statistics.</p>
<a href="platforms.json" download>All measurements (JSON)</a>
<h3>Physical device budgets · awaiting measurements</h3>
<p>Provisional p99 ceilings are 20 ms on Playdate and 16.67 ms on mobile and web. The device gate requires separate evidence. Metered runs use a device-specific energy budget in µJ per frame.</p>
<a href="hardware-limits.json" download>Hardware limits (JSON)</a></section>'''


if __name__ == "__main__":
    data = json.loads(Path(sys.argv[1]).read_text())
    limits = json.loads((HERE / "limits.json").read_text())
    errors = check(data, limits)
    if errors:
        sys.exit("\n".join(errors))
    path = DOCS / "summary.html"
    html = path.read_text()
    marker = '<section class="panel full" id="platforms">'
    if marker in html:
        start = html.index(marker)
        html = html[:start] + html[html.index("</section>", start)+len("</section>"):].lstrip("\n")
    anchor = "<!-- coverage end -->\n"
    if html.count(anchor) != 1:
        sys.exit("Missing coverage anchor")
    (DOCS / "platforms.json").write_text(json.dumps(data, indent=2, sort_keys=True)+"\n")
    (DOCS / "hardware-limits.json").write_bytes((HERE / "hardware.json").read_bytes())
    path.write_text(html.replace(anchor, anchor + panel(data, limits) + "\n"))
