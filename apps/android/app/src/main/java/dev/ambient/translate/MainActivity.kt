package dev.ambient.translate

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                AmbientReaderApp(
                    sharedUrl = getSharedUrlFromIntent(),
                )
            }
        }
    }

    private fun getSharedUrlFromIntent(): String? {
        return intent?.takeIf { it.action == android.content.Intent.ACTION_SEND }
            ?.getStringExtra(android.content.Intent.EXTRA_TEXT)
            ?.takeIf { it.startsWith("http://") || it.startsWith("https://") || it.startsWith("inline:") }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AmbientReaderApp(sharedUrl: String?) {
    var currentUrl by remember { mutableStateOf(sharedUrl ?: "") }
    var readerState by remember { mutableStateOf<ReaderState>(ReaderState.Home) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Ambient Translate") },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.primaryContainer,
                ),
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp),
        ) {
            when (val state = readerState) {
                is ReaderState.Home -> HomeScreen(
                    url = currentUrl,
                    onUrlChange = { currentUrl = it },
                    onOpen = { url ->
                        if (isValidUrl(url)) {
                            readerState = ReaderState.Reading(url)
                        }
                    },
                )
                is ReaderState.Reading -> ReaderScreen(
                    url = state.url,
                    onBack = { readerState = ReaderState.Home },
                )
            }
        }
    }
}

sealed class ReaderState {
    data object Home : ReaderState()
    data class Reading(val url: String) : ReaderState()
}

@Composable
fun HomeScreen(
    url: String,
    onUrlChange: (String) -> Unit,
    onOpen: (String) -> Unit,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Reader", fontSize = 24.sp)
        Text(
            "Paste a URL or share a link to read with local translation.",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        OutlinedTextField(
            value = url,
            onValueChange = onUrlChange,
            label = { Text("URL (https://...)") },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
        )
        Button(
            onClick = { onOpen(url.trim()) },
            enabled = url.isNotBlank(),
        ) {
            Text("Open Reader")
        }
    }
}

@Composable
fun ReaderScreen(
    url: String,
    onBack: () -> Unit,
) {
    Column(
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(onClick = onBack) { Text("← Back") }
            Text(
                url.takeLast(40),
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        // Translation mode selector
        var mode by remember { mutableStateOf("TRANSLATED") }
        Row(
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            listOf("ORIGINAL", "TRANSLATED", "BILINGUAL").forEach { m ->
                FilterChip(
                    selected = mode == m,
                    onClick = { mode = m },
                    label = { Text(m.take(4)) },
                )
            }
        }

        // Real WebView with DOM extraction bridge; extracted segments run
        // through the on-device Rust core (UniFFI) and the on-device
        // ONNX NMT (P8: local Chinese rendered INTO the page DOM).
        var extractedCount by remember { mutableStateOf(0) }
        var translateCount by remember { mutableStateOf(0) }
        var coreStatus by remember { mutableStateOf("loading…") }
        var nmtStatus by remember { mutableStateOf("nmt: init…") }
        var firstChinese by remember { mutableStateOf<String?>(null) }
        // Translated results by segment id (for mode re-render).
        val resultsById = remember { mutableStateMapOf<String, ContractPipeline.SegmentResult>() }
        var nmtWebView by remember { mutableStateOf<android.webkit.WebView?>(null) }

        fun renderIntoDom(wv: android.webkit.WebView?, m: String) {
            if (wv == null || resultsById.isEmpty()) return
            val arr = org.json.JSONArray()
            resultsById.values.forEach { r ->
                arr.put(org.json.JSONObject().apply {
                    put("id", r.id)
                    put("runs", org.json.JSONArray().apply {
                        r.runs.forEach { run ->
                            put(org.json.JSONObject().apply {
                                put("text", run.text)
                                put("isProtected", run.isProtected)
                            })
                        }
                    })
                })
            }
            wv.evaluateJavascript(
                "window.__ambientReader && window.__ambientReader.render('$mode', $arr)", null)
        }

        LaunchedEffect(Unit) {
            coreStatus = try {
                val v = TranslateEngine.core().contractVersion()
                "rust-core v$v"
            } catch (e: Exception) {
                "rust-core FAILED: ${e.message}"
            }
            nmtStatus = try {
                val dir = java.io.File("/data/local/tmp/ambient-models")
                if (dir.isDirectory) {
                    TranslateEngine.initializeNmt(dir)
                    "nmt: ready ${OnnxNmtEngine.modelLoadMs}ms"
                } else {
                    "nmt: no models at ${dir.path}"
                }
            } catch (e: Exception) {
                "nmt FAILED: ${e.message}"
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
        ) {
            ReaderWebView(
                url = url,
                mode = mode,
                onRenderMode = { wv, m ->
                    nmtWebView = wv
                    renderIntoDom(wv, m)
                },
                onSegmentsReady = { segments, isNew ->
                    extractedCount += segments.size
                    if (segments.isEmpty()) return@ReaderWebView
                    kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch {
                        var translated = 0
                        var firstCjk: String? = null
                        for (seg in segments) {
                            val r = ContractPipeline.translate(seg, "android-reader")
                            resultsById[r.id] = r
                            if (r.runs.any { run -> run.text.any { it >= '\u4e00' && it <= '\u9fff' } }) {
                                translated++
                                if (firstCjk == null) firstCjk = r.rendered
                            }
                        }
                        translateCount = translated
                        android.util.Log.i(
                            "AmbientReader",
                            (if (isNew) "DYNAMIC " else "") +
                                "segments=${segments.size} translated=$translated " +
                                "nmtCalls=${ContractPipeline.nmtCalls}",
                        )
                        firstCjk?.let {
                            if (firstChinese == null) firstChinese = it
                        }
                        // Render into the live DOM on the UI thread.
                        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Main) {
                            renderIntoDom(nmtWebView, mode)
                        }
                    }
                },
            )
        }
        Text(
            "$coreStatus | $nmtStatus | seg: $extractedCount zh: $translateCount",
            fontSize = 11.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (firstChinese != null) {
            Text(
                "中文: $firstChinese",
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.primary,
            )
        }
    }
}

fun isValidUrl(url: String): Boolean {
    // "inline:<urlsafe-base64>" = embedded page for the offline E2E.
    if (url.startsWith("inline:")) return url.length > 64
    return try {
        val uri = android.net.Uri.parse(url)
        val scheme = uri.scheme ?: return false
        scheme == "http" || scheme == "https"
    } catch (_: Exception) {
        false
    }
}
