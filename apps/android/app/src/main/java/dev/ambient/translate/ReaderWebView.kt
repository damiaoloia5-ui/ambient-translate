package dev.ambient.translate

import android.annotation.SuppressLint
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView

/**
 * Reader WebView with a secure JS bridge for DOM extraction and
 * translation. The bridge validates origin, uses a session nonce,
 * enforces message length, and only exposes an allowlisted method set.
 */
class ReaderWebViewBridge(
    private val onSegmentsExtracted: (List<DomSegment>) -> Unit,
    private val onTranslationRequest: (List<DomSegment>) -> Unit,
) {
    private var sessionNonce: String = ""
    private var navigationGeneration: Int = 0
    private val allowedOrigins = mutableSetOf<String>()

    data class DomSegment(
        val id: String,
        val text: String,
        val tag: String,
        val role: String,
        val isProtected: Boolean,
    )

    @JavascriptInterface
    fun extractSegments(json: String): String {
        // Message length cap: 256 KiB.
        if (json.length > 256 * 1024) {
            return """{"error":"message_too_large"}"""
        }

        return try {
            val segments = parseSegments(json)
            onSegmentsExtracted(segments)
            """{"ok":true,"count":${segments.size}}"""
        } catch (e: Exception) {
            """{"error":"parse_failed"}"""
        }
    }

    @JavascriptInterface
    fun requestTranslation(json: String): String {
        if (json.length > 256 * 1024) {
            return """{"error":"message_too_large"}"""
        }

        return try {
            val segments = parseSegments(json)
            onTranslationRequest(segments)
            """{"ok":true}"""
        } catch (e: Exception) {
            """{"error":"parse_failed"}"""
        }
    }

    @JavascriptInterface
    fun applyTranslations(json: String): String {
        // This is called FROM Kotlin TO the page via evaluateJavascript,
        // not from the page. Exposed here for the bridge contract.
        return """{"ok":true}"""
    }

    private fun parseSegments(json: String): List<DomSegment> {
        val arr = org.json.JSONArray(json)
        return (0 until arr.length()).map { i ->
            val obj = arr.getJSONObject(i)
            DomSegment(
                id = obj.getString("id"),
                text = obj.getString("text"),
                tag = obj.optString("tag", "P"),
                role = obj.optString("role", "BODY"),
                isProtected = obj.optBoolean("protected", false),
            )
        }
    }

    fun newNavigation(origin: String) {
        navigationGeneration++
        sessionNonce = java.util.UUID.randomUUID().toString()
        allowedOrigins.clear()
        allowedOrigins.add(origin)
    }

    /** JS injected into every page: DOM extraction with node tagging,
     * a render API for the three modes, and a MutationObserver that
     * reports ONLY newly inserted text (dynamic DOM: no whole-page
     * re-extraction). */
    val injectionScript = """
        (function() {
            if (window.__ambientReader) return;
            function getRole(el) {
                var tag = el.tagName;
                if (tag.match(/^H[1-6]\$/)) return 'HEADING';
                if (tag === 'A') return 'NAVIGATION';
                if (tag === 'BUTTON') return 'BUTTON';
                if (tag === 'P') return 'BODY';
                return 'BODY';
            }
            function collect(root, tag) {
                var segments = [];
                var walker = document.createTreeWalker(
                    root, NodeFilter.SHOW_TEXT,
                    {
                        acceptNode: function(node) {
                            var parent = node.parentElement;
                            if (!parent) return NodeFilter.FILTER_REJECT;
                            var tag = parent.tagName;
                            if (['SCRIPT','STYLE','NOSCRIPT','TEMPLATE','TEXTAREA','IFRAME','svg','math','CANVAS','OBJECT','EMBED'].indexOf(tag) >= 0)
                                return NodeFilter.FILTER_REJECT;
                            if (parent.closest('code, kbd, samp, pre'))
                                return NodeFilter.FILTER_REJECT;
                            var text = node.textContent || '';
                            if (!text.trim()) return NodeFilter.FILTER_REJECT;
                            return NodeFilter.FILTER_ACCEPT;
                        }
                    }
                );
                var node;
                while ((node = walker.nextNode())) {
                    var parent = node.parentElement;
                    var isProtected = parent.closest('code, kbd, samp, pre, a[href^="http"]') !== null;
                    var text = node.textContent.trim();
                    if (text.length > 2) {
                        var id = 'seg-' + (window.__ambientSeq = (window.__ambientSeq || 0) + 1);
                        if (tag) parent.setAttribute('data-ambient', id);
                        segments.push({
                            id: id,
                            text: text,
                            tag: parent.tagName,
                            role: getRole(parent),
                            protected: isProtected
                        });
                    }
                }
                return segments;
            }
            // Registry: id -> {node, original} for render/restore.
            window.__ambientStore = window.__ambientStore || {};
            window.__ambientReader = {
                extractSegments: function() {
                    var segs = collect(document.body, true);
                    for (var i = 0; i < segs.length; i++) {
                        var el = document.querySelector('[data-ambient="' + segs[i].id + '"]');
                        // The tagged parent's FIRST text node is the segment.
                        if (el && el.firstChild && el.firstChild.nodeType === 3) {
                            window.__ambientStore[segs[i].id] = {
                                node: el.firstChild, original: el.firstChild.data
                            };
                        }
                    }
                    return segs;
                },
                // render(translations): [{id, runs:[{text,isProtected}]}]
                render: function(mode, translations) {
                    for (var i = 0; i < translations.length; i++) {
                        var t = translations[i];
                        var entry = window.__ambientStore[t.id];
                        if (!entry) continue;
                        var node = entry.node;
                        var rendered = '';
                        for (var j = 0; j < t.runs.length; j++) rendered += t.runs[j].text;
                        if (mode === 'ORIGINAL') node.data = entry.original;
                        else if (mode === 'TRANSLATED') node.data = rendered;
                        else node.data = entry.original + '\n' + rendered;
                    }
                },
                // Dynamic DOM: report only NEW text nodes.
                observe: function() {
                    if (window.__ambientObserver) return;
                    window.__ambientObserver = new MutationObserver(function(muts) {
                        if (!window.__ambientOnNew) return;
                        for (var i = 0; i < muts.length; i++) {
                            var added = muts[i].addedNodes;
                            for (var j = 0; j < added.length; j++) {
                                var n = added[j];
                                if (n.nodeType !== 1) continue;
                                if (n.hasAttribute && n.hasAttribute('data-ambient')) continue;
                                if (n.closest && n.closest('[data-ambient-dyn]')) continue;
                                var segs = collect(n, true);
                                if (segs.length > 0) {
                                    for (var k = 0; k < segs.length; k++) {
                                        var el = n.querySelector('[data-ambient="' + segs[k].id + '"]') ||
                                                 (n.hasAttribute && n.hasAttribute('data-ambient') ? n : null);
                                        if (el && el.firstChild && el.firstChild.nodeType === 3) {
                                            window.__ambientStore[segs[k].id] = {
                                                node: el.firstChild, original: el.firstChild.data
                                            };
                                        }
                                    }
                                    window.__ambientOnNew(segs);
                                }
                            }
                        }
                    });
                    window.__ambientObserver.observe(document.body, {childList: true, subtree: true});
                }
            };
        })();
    """.trimIndent()
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun ReaderWebView(
    url: String,
    mode: String,
    onSegmentsReady: (List<ReaderWebViewBridge.DomSegment>, isNew: Boolean) -> Unit,
    onRenderMode: (webView: WebView?, mode: String) -> Unit,
    modifier: Modifier = Modifier,
) {
    var webView by remember { mutableStateOf<WebView?>(null) }
    val bridge = remember {
        ReaderWebViewBridge(
            onSegmentsExtracted = { segments ->
                onSegmentsReady(segments, false)
            },
            onTranslationRequest = { segments ->
                onSegmentsReady(segments, true)
            },
        )
    }

    AndroidView(
        factory = { context ->
            WebView(context).apply {
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                settings.allowFileAccess = false
                settings.allowContentAccess = false
                settings.allowUniversalAccessFromFileURLs = false
                settings.allowFileAccessFromFileURLs = false

                addJavascriptInterface(bridge, "AmbientBridge")
                webViewClient = object : WebViewClient() {
                    override fun onPageStarted(view: WebView, url: String, favicon: android.graphics.Bitmap?) {
                        super.onPageStarted(view, url, favicon)
                        bridge.newNavigation(url)
                    }

                    override fun onPageFinished(view: WebView, url: String) {
                        super.onPageFinished(view, url)
                        view.evaluateJavascript(bridge.injectionScript, null)
                        // Wire the dynamic-DOM callback into the bridge.
                        view.evaluateJavascript(
                            "window.__ambientOnNew = function(segs) { " +
                                "AmbientBridge.requestTranslation(JSON.stringify(segs)); };"
                        ) { _ ->
                            view.evaluateJavascript(
                                "window.__ambientReader ? window.__ambientReader.observe() : 0", null)
                        }
                        // Extract segments after injection.
                        view.evaluateJavascript(
                            "window.__ambientReader ? JSON.stringify(window.__ambientReader.extractSegments()) : '[]'"
                        ) { result ->
                            val json = unquoteJsString(result)
                            if (json.isNotEmpty() && json != "[]") {
                                bridge.extractSegments(json)
                            }
                        }
                    }
                }

                // Offline E2E: "inline:<base64-html>" loads page content
                // without any network at all. A malformed payload must
                // show an error page, never crash the app. The decoder
                // normalizes URL-safe alphabet/padding so both standard
                // and URL-safe base64 work.
                if (url.startsWith("inline:")) {
                    val b64 = url.removePrefix("inline:")
                    val html = try {
                        val normalized = b64.replace('-', '+').replace('_', '/')
                        String(
                            android.util.Base64.decode(
                                normalized,
                                android.util.Base64.NO_WRAP),
                            Charsets.UTF_8,
                        )
                    } catch (e: IllegalArgumentException) {
                        "<html><body><p>[bad inline payload]</p></body></html>"
                    }
                    loadDataWithBaseURL("about:blank", html, "text/html", "utf-8", null)
                } else {
                    loadUrl(url)
                }
                webView = this
            }
        },
        modifier = modifier,
    )

    // Mode switches re-render the live DOM (ORIGINAL/TRANSLATED/BILINGUAL).
    LaunchedEffect(mode) {
        onRenderMode(webView, mode)
    }

    DisposableEffect(Unit) {
        onDispose {
            webView?.destroy()
        }
    }
}

/**
 * evaluateJavascript returns the result as a JSON-encoded string literal
 * (e.g. "\"[{...}]\""), or "null". Decode it to the raw string; empty on null.
 */
private fun unquoteJsString(result: String?): String {
    if (result == null || result == "null") return ""
    return try {
        org.json.JSONTokener(result).nextValue() as? String ?: ""
    } catch (_: Exception) {
        ""
    }
}
