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
            ?.takeIf { it.startsWith("http://") || it.startsWith("https://") }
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
        // ONNX NMT (P8: local Chinese output, no PC, no cloud).
        var extractedCount by remember { mutableStateOf(0) }
        var translateCount by remember { mutableStateOf(0) }
        var coreStatus by remember { mutableStateOf("loading…") }
        var nmtStatus by remember { mutableStateOf("nmt: init…") }
        var firstChinese by remember { mutableStateOf<String?>(null) }
        var pendingProse by remember { mutableStateOf<String?>(null) }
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
        // NMT probe: runs when BOTH the segments and the engine are
        // ready (whichever arrives last), off the UI thread.
        LaunchedEffect(pendingProse, nmtStatus) {
            val prose = pendingProse ?: return@LaunchedEffect
            if (!TranslateEngine.nmtReady) return@LaunchedEffect
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) {
                val r = TranslateEngine.nmtTranslate(prose)
                // Shared-core repetition fold (same as desktop broker).
                val folded = r?.let { TranslateEngine.core().foldRepetition(it.text) }
                if (folded != null && folded.any { it >= '\u4e00' && it <= '\u9fff' }) {
                    firstChinese = folded
                    android.util.Log.i(
                        "AmbientReader",
                        "NMT_E2E src='${prose.take(60)}' -> '$folded' steps=${r.decodeSteps} ms=${r.elapsedMs}",
                    )
                } else if (r != null) {
                    android.util.Log.w("AmbientReader", "NMT_E2E no CJK: '$folded' (${r.elapsedMs}ms)")
                }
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
                onSegmentsReady = { segments ->
                    extractedCount = segments.size
                    if (segments.isNotEmpty()) {
                        val analyzed = TranslateEngine.analyzeAll(segments)
                        translateCount = analyzed.count { it.action == "TRANSLATE" }
                        android.util.Log.i(
                            "AmbientReader",
                            "analyzed=${analyzed.size} translate=${translateCount} " +
                                analyzed.take(3).joinToString("; ") {
                                    "${it.id}:${it.action}"
                                },
                        )
                        if (pendingProse == null) {
                            analyzed.firstOrNull { it.action == "TRANSLATE" }?.let {
                                pendingProse = it.rawText
                            }
                        }
                    }
                },
            )
        }
        Text(
            "$coreStatus | $nmtStatus | seg: $extractedCount to-x: $translateCount",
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
    return try {
        val uri = android.net.Uri.parse(url)
        val scheme = uri.scheme ?: return false
        scheme == "http" || scheme == "https"
    } catch (_: Exception) {
        false
    }
}
