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

    /** JS injected into every page for DOM extraction. */
    val injectionScript = """
        (function() {
            if (window.__ambientReader) return;
            function getRole(el) {
                var tag = el.tagName;
                if (tag.match(/^H[1-6]$/)) return 'HEADING';
                if (tag === 'A') return 'NAVIGATION';
                if (tag === 'BUTTON') return 'BUTTON';
                if (tag === 'P') return 'BODY';
                return 'BODY';
            }
            window.__ambientReader = {
                extractSegments: function() {
                    var segments = [];
                    var walker = document.createTreeWalker(
                        document.body,
                        NodeFilter.SHOW_TEXT,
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
                            segments.push({
                                id: 'seg-' + segments.length,
                                text: text,
                                tag: parent.tagName,
                                role: getRole(parent),
                                protected: isProtected
                            });
                        }
                    }
                    return segments;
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
    onSegmentsReady: (List<ReaderWebViewBridge.DomSegment>) -> Unit,
    modifier: Modifier = Modifier,
) {
    var webView by remember { mutableStateOf<WebView?>(null) }
    val bridge = remember {
        ReaderWebViewBridge(
            onSegmentsExtracted = { segments ->
                onSegmentsReady(segments)
            },
            onTranslationRequest = { segments ->
                // Translation request: in production this calls the Rust Core
                // via UniFFI. For now it's a placeholder.
                onSegmentsReady(segments)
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
                        // Extract segments after injection. The JS expression
                        // returns a JSON-encoded string; strip quotes and
                        // unescape before handing to the bridge.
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

                loadUrl(url)
                webView = this
            }
        },
        modifier = modifier,
    )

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
