#!/usr/bin/env python3
"""Generate the P3-FULL browser fixture matrix (24+ fixtures).

Each fixture is a standalone HTML page exercising one specific feature.
Playwright loads each in Chrome and Edge with the extension and verifies:
- Translation works (Chinese text appears)
- Protected content stays intact
- Page interactions still work
- Original can be restored
"""
from __future__ import annotations

import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "tests/fixtures/web/pages"

BASE_CSS = """
<style>
body { font: 14px system-ui, sans-serif; max-width: 800px; margin: 20px auto; padding: 0 20px; }
code, pre { background: #f4f4f4; padding: 2px 6px; border-radius: 3px; font-family: Consolas, monospace; }
a { color: #0066cc; }
input, textarea { padding: 4px 8px; border: 1px solid #ccc; border-radius: 3px; }
button { padding: 6px 16px; cursor: pointer; }
</style>
"""

FIXTURES = {}

FIXTURES["01_plain_article"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>The History of Computing</h1>
<p>The first electronic computers were massive machines that filled entire rooms. They used vacuum tubes and consumed enormous amounts of electricity.</p>
<p>Modern computers fit in your pocket and are millions of times more powerful than their predecessors.</p>
</body></html>"""

FIXTURES["02_code_protection"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Development Guide</h1>
<p>Run the following command to install dependencies:</p>
<pre><code>npm install --save-dev typescript</code></pre>
<p>For production deployment, use:</p>
<pre><code>docker compose up -d</code></pre>
<p>The configuration file uses JSON format.</p>
</body></html>"""

FIXTURES["03_url_protection"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>API Documentation</h1>
<p>The full API reference is available at <a href="https://api.example.com/v2/docs">https://api.example.com/v2/docs</a>.</p>
<p>Source code: <a href="https://github.com/example/project">https://github.com/example/project</a></p>
<p>Please refer to the documentation for more details.</p>
</body></html>"""

FIXTURES["04_mixed_content"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Getting Started</h1>
<p>Before starting, run <code>npm install</code> to install all dependencies.</p>
<p>The server runs on <code>https://localhost:3000</code> by default.</p>
<p>Configuration is stored in <code>/etc/app/config.json</code>.</p>
</body></html>"""

FIXTURES["05_form_elements"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>User Registration</h1>
<form>
<label for="name">Full Name:</label><br>
<input type="text" id="name" placeholder="Enter your full name"><br><br>
<label for="email">Email Address:</label><br>
<input type="email" id="email" placeholder="you@example.com"><br><br>
<label for="bio">Biography:</label><br>
<textarea id="bio" rows="4" placeholder="Tell us about yourself"></textarea><br><br>
<button type="submit">Submit Registration</button>
<button type="reset">Clear Form</button>
</form>
</body></html>"""

FIXTURES["06_contenteditable"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Rich Text Editor</h1>
<div contenteditable="true" style="border:1px solid #ccc; padding:10px; min-height:60px;">
This is editable content. You can modify this text directly.
</div>
<p>Try editing the text above.</p>
</body></html>"""

FIXTURES["07_table_data"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>System Requirements</h1>
<table border="1" style="border-collapse:collapse;">
<tr><th>Component</th><th>Minimum</th><th>Recommended</th></tr>
<tr><td>Processor</td><td>Dual-core 2.0 GHz</td><td>Quad-core 3.0 GHz</td></tr>
<tr><td>Memory</td><td>4 GB RAM</td><td>8 GB RAM</td></tr>
<tr><td>Storage</td><td>1 GB available</td><td>5 GB available</td></tr>
<tr><td>Network</td><td>Broadband</td><td>Fiber optic</td></tr>
</table>
</body></html>"""

FIXTURES["08_buttons_tooltips"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Dashboard Controls</h1>
<button title="Save all changes to the server">Save Changes</button>
<button title="Undo the last modification">Undo</button>
<button title="Delete this item permanently">Delete Item</button>
<p>Hover over the buttons to see tooltips.</p>
</body></html>"""

FIXTURES["09_navigation_aria"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<nav aria-label="Main navigation">
<ul>
<li><a href="#" aria-label="Go to home page">Home</a></li>
<li><a href="#" aria-label="View all products">Products</a></li>
<li><a href="#" aria-label="Read about our company">About Us</a></li>
<li><a href="#" aria-label="Contact customer support">Contact</a></li>
</ul>
</nav>
<h1>Welcome to Our Website</h1>
<p>Use the navigation menu above to explore different sections.</p>
</body></html>"""

FIXTURES["10_dynamic_mutation"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Dynamic Content Test</h1>
<p>This paragraph is static content that should be translated.</p>
<div id="dynamic"></div>
<button onclick="addContent()">Add More Content</button>
<script>
let count = 0;
function addContent() {{
    count++;
    const div = document.getElementById('dynamic');
    const p = document.createElement('p');
    p.textContent = `Dynamic paragraph number ${{count}} was added by JavaScript.`;
    div.appendChild(p);
}}
// Auto-add content after 2 seconds to test MutationObserver.
setTimeout(addContent, 2000);
setTimeout(addContent, 4000);
</script>
</body></html>"""

FIXTURES["11_spa_navigation"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1 id="title">Page One</h1>
<div id="content">
<p>This is the content of page one. It should be translated.</p>
</div>
<nav>
<button onclick="goPage1()">Go to Page 1</button>
<button onclick="goPage2()">Go to Page 2</button>
</nav>
<script>
function goPage1() {{
    history.pushState({{}}, '', '/page1');
    document.getElementById('title').textContent = 'Page One';
    document.getElementById('content').innerHTML = '<p>This is the content of page one.</p>';
}}
function goPage2() {{
    history.pushState({{}}, '', '/page2');
    document.getElementById('title').textContent = 'Page Two';
    document.getElementById('content').innerHTML = '<p>This is the content of page two with different text.</p>';
}}
</script>
</body></html>"""

FIXTURES["12_same_origin_iframe"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Main Page with Iframe</h1>
<p>This is the parent page content that should be translated.</p>
<iframe src="about:blank" id="childFrame" width="600" height="200" style="border:1px solid #ccc;"></iframe>
<script>
const frame = document.getElementById('childFrame');
// about:blank iframes finish loading at insertion, BEFORE this script
// runs, so onload would never fire - write directly instead.
const writeFrame = () => {{
    frame.contentDocument.body.innerHTML = '<h2>Iframe Content</h2><p>This text is inside the same-origin iframe.</p>';
}};
if (frame.contentDocument && frame.contentDocument.readyState === 'complete') writeFrame();
else frame.onload = writeFrame;
</script>
</body></html>"""

FIXTURES["13_open_shadow_dom"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Shadow DOM Test</h1>
<p>This paragraph is in the light DOM and should be translated.</p>
<div id="shadow-host"></div>
<script>
const host = document.getElementById('shadow-host');
const shadow = host.attachShadow({{ mode: 'open' }});
shadow.innerHTML = `
    <style>p {{ color: #666; font-style: italic; }}</style>
    <p>This text is inside the shadow DOM and should also be translated.</p>
    <code>shadow-command --flag</code>
`;
</script>
</body></html>"""

FIXTURES["14_error_messages"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Error Handling Examples</h1>
<div role="alert" style="color:red; padding:10px; border:1px solid red;">
Error: The server rejected the request because the session has expired.
</div>
<div role="alert" style="color:orange; padding:10px; border:1px solid orange; margin-top:10px;">
Warning: This feature is not available in your current browser version.
</div>
</body></html>"""

FIXTURES["15_version_numbers"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Release Notes</h1>
<p>Version 2.4.1 includes several important security fixes.</p>
<p>The minimum supported version of Node.js is 18.0.0.</p>
<p>Updated dependencies: react@18.2.0, webpack@5.89.0.</p>
<p>Build hash: abc123def456</p>
</body></html>"""

FIXTURES["16_sensitive_fields"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Login Form</h1>
<form>
<label for="user">Username:</label><br>
<input type="text" id="user"><br><br>
<label for="pass">Password:</label><br>
<input type="password" id="pass"><br><br>
<label for="token">API Token:</label><br>
<input type="password" id="token"><br><br>
<button type="submit">Sign In</button>
</form>
</body></html>"""

FIXTURES["17_long_text"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Extended Documentation</h1>
<p>{"The comprehensive documentation covers all aspects of the system architecture, including detailed explanations of each component and its interactions with other parts of the platform. " * 5}</p>
</body></html>"""

FIXTURES["18_empty_minimal"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<p>OK</p>
</body></html>"""

FIXTURES["19_numbers_only"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<p>42</p>
<p>3.14159</p>
<p>2026-09-20</p>
<p>0x7FFF</p>
</body></html>"""

FIXTURES["20_nested_lists"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Configuration Options</h1>
<ul>
<li>General Settings
    <ul>
    <li>Language preference: English</li>
    <li>Theme: Dark mode enabled by default</li>
    </ul>
</li>
<li>Advanced Settings
    <ul>
    <li>Maximum connections: 100</li>
    <li>Timeout duration: 30 seconds</li>
    </ul>
</li>
</ul>
</body></html>"""

FIXTURES["21_placeholders"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Search and Filters</h1>
<input type="text" placeholder="Search documentation..." style="width:300px;">
<br><br>
<input type="email" placeholder="Enter your email for updates" style="width:300px;">
<br><br>
<select>
<option value="" disabled selected>Choose a category...</option>
<option value="tech">Technical Documentation</option>
<option value="guide">User Guide</option>
</select>
</body></html>"""

FIXTURES["22_inline_formatting"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Formatting Test</h1>
<p>This text contains <strong>bold</strong>, <em>italic</em>, and <u>underlined</u> text.</p>
<p>It also has a <a href="https://example.com">link to example.com</a> in the middle.</p>
<p>And some <code>inline code</code> for technical terms.</p>
</body></html>"""

FIXTURES["23_infinite_scroll"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Infinite Scroll Test</h1>
<div id="items"></div>
<div id="sentinel" style="height:1px;"></div>
<script>
let itemNum = 0;
function addItem() {{
    itemNum++;
    const items = document.getElementById('items');
    const p = document.createElement('p');
    p.textContent = `Article item number ${{itemNum}} with some English text content for translation testing.`;
    items.appendChild(p);
}}
// Initial items.
for (let i = 0; i < 5; i++) addItem();
// IntersectionObserver for infinite scroll simulation.
const observer = new IntersectionObserver(entries => {{
    if (entries[0].isIntersecting && itemNum < 15) {{
        addItem();
    }}
}});
observer.observe(document.getElementById('sentinel'));
</script>
</body></html>"""

FIXTURES["24_react_like_updates"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>State Update Test</h1>
<p id="status">Click the button to update the state.</p>
<p>Current count: <span id="count">0</span></p>
<button onclick="update()">Increment Counter</button>
<script>
let n = 0;
function update() {{
    n++;
    document.getElementById('count').textContent = n;
    document.getElementById('status').textContent = `The counter has been updated ${{n}} times.`;
    // Simulate React re-render by replacing the node content.
    const status = document.getElementById('status');
    const newText = document.createTextNode(`The counter has been updated to ${{n}}.`);
    status.replaceChildren(newText);
}}
</script>
</body></html>"""

FIXTURES["25_stale_response"] = f"""<!DOCTYPE html><html lang="en"><head><meta charset="utf-8">{BASE_CSS}</head><body>
<h1>Stale Response Test</h1>
<p id="content">Initial content that will change quickly.</p>
<script>
// Change content rapidly to test stale response handling.
setTimeout(() => {{
    document.getElementById('content').textContent = 'Updated content after 1 second.';
}}, 1000);
setTimeout(() => {{
    document.getElementById('content').textContent = 'Final content after 2 seconds.';
}}, 2000);
</script>
</body></html>"""


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    for name, html in FIXTURES.items():
        path = OUT / f"{name}.html"
        path.write_text(html, encoding="utf-8")
        print(f"  {name}.html")

    manifest = {
        "totalFixtures": len(FIXTURES),
        "categories": sorted(set(k.split("_", 1)[1] if "_" in k else k for k in FIXTURES)),
        "fixtures": sorted(FIXTURES.keys()),
    }
    (OUT / "manifest.json").write_text(json.dumps(manifest, indent=2))
    print(f"\nGenerated {len(FIXTURES)} fixtures")
    return 0


if __name__ == "__main__":
    import sys
    sys.exit(main())
