package dev.ambient.translate

import android.Manifest
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import dev.ambient.translate.subtitle.SubtitleEngine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                AmbientApp(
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

enum class AppState { Home, Subtitle, Reading }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AmbientApp(sharedUrl: String?) {
    var currentUrl by remember { mutableStateOf(sharedUrl ?: "") }
    var state by remember {
        mutableStateOf(if (sharedUrl == null) AppState.Home else AppState.Reading)
    }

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
            when (state) {
                AppState.Home -> HomeScreen(
                    url = currentUrl,
                    onUrlChange = { currentUrl = it },
                    onOpen = { url ->
                        if (isValidUrl(url)) state = AppState.Reading
                    },
                    onSubtitle = { state = AppState.Subtitle },
                )
                AppState.Reading -> ReaderScreen(
                    url = currentUrl,
                    onBack = { state = AppState.Home },
                )
                AppState.Subtitle -> LiveSubtitleScreen(
                    onBack = { state = AppState.Home },
                )
            }
        }
    }
}

@Composable
fun HomeScreen(
    url: String,
    onUrlChange: (String) -> Unit,
    onOpen: (String) -> Unit,
    onSubtitle: () -> Unit,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("实时字幕", fontSize = 24.sp)
        Text(
            "播放英文内容，点击开始，屏幕会出现中文字幕",
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Button(
            onClick = onSubtitle,
            modifier = Modifier.fillMaxWidth().height(52.dp),
        ) {
            Text("开始字幕", fontSize = 18.sp)
        }
        Spacer(Modifier.height(16.dp))
        Text("网页阅读", fontSize = 16.sp)
        OutlinedTextField(
            value = url,
            onValueChange = onUrlChange,
            label = { Text("网址 (https://...)") },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
        )
        Button(
            onClick = { onOpen(url.trim()) },
            enabled = url.isNotBlank(),
        ) {
            Text("打开阅读")
        }
    }
}

/**
 * The live-subtitle product screen: one-time engine init (models
 * load from the PACKAGED assets), RECORD_AUDIO runtime flow, mic
 * capture start/stop, and the bilingual line rendered from the
 * REAL pipeline (VAD -> zipformer -> state machine -> NMT).
 */
@Composable
fun LiveSubtitleScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    var engineError by remember { mutableStateOf<String?>(null) }
    var ready by remember { mutableStateOf(SubtitleEngine.isReady) }
    var listening by remember { mutableStateOf(false) }
    var english by remember { mutableStateOf("") }
    var chinese by remember { mutableStateOf("") }
    var status by remember { mutableStateOf("准备中…") }

    val projectionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.StartActivityForResult(),
    ) { result ->
        if (result.resultCode == android.app.Activity.RESULT_OK && result.data != null) {
            val svc = android.content.Intent(
                context,
                dev.ambient.translate.subtitle.SubtitleCaptureService::class.java,
            ).putExtra(
                dev.ambient.translate.subtitle.SubtitleCaptureService.EXTRA_MODE, "playback",
            ).putExtra(
                dev.ambient.translate.subtitle.SubtitleCaptureService.EXTRA_RESULT_CODE,
                result.resultCode,
            ).putExtra(
                dev.ambient.translate.subtitle.SubtitleCaptureService.EXTRA_RESULT_DATA,
                result.data,
            )
            context.startForegroundService(svc)
            listening = true
            status = "正在监听设备播放"
        } else {
            status = "系统授权被拒绝"
        }
    }

    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            val ok = SubtitleEngine.startMicrophone(context)
            listening = ok
            status = if (ok) "正在监听声音" else "无法启动麦克风，请重试"
        } else {
            status = "需要麦克风权限才能识别字幕，请到设置中允许"
        }
    }

    DisposableEffect(Unit) {
        SubtitleEngine.onLine = { en, zh, _ ->
            english = en
            chinese = zh
        }
        onDispose {
            SubtitleEngine.stop()
            SubtitleEngine.onLine = null
        }
    }

    LaunchedEffect(Unit) {
        if (!SubtitleEngine.isReady) {
            status = "加载识别与翻译模型…"
            val err = withContext(Dispatchers.IO) {
                SubtitleEngine.initialize(context)
            }
            if (err != null) {
                engineError = err
                status = "模型加载失败"
            } else {
                ready = true
                status = "已就绪，点击开始"
            }
        } else {
            ready = true
            status = "已就绪，点击开始"
        }
    }

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(status, fontSize = 15.sp)
        if (engineError != null) {
            Text(
                engineError ?: "",
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.error,
            )
        }
        Button(
            onClick = {
                if (listening) {
                    SubtitleEngine.stop()
                    stopPlaybackService(context)
                    listening = false
                    status = "已停止，可再次开始"
                } else if (ready) {
                    val granted = ContextCompat.checkSelfPermission(
                        context, Manifest.permission.RECORD_AUDIO,
                    ) == PackageManager.PERMISSION_GRANTED
                    if (granted) {
                        val ok = SubtitleEngine.startMicrophone(context)
                        listening = ok
                        status = if (ok) "正在监听声音（麦克风）" else "无法启动麦克风，请重试"
                    } else {
                        permissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
                    }
                }
            },
            enabled = ready && engineError == null,
            modifier = Modifier.fillMaxWidth().height(52.dp),
        ) {
            Text(if (listening) "停止字幕" else "开始字幕（麦克风）", fontSize = 18.sp)
        }
        // 播放内录（需系统授权）：the MediaProjection consent system
        // dialog then starts the capture service with the projection.
        OutlinedButton(
            onClick = {
                if (listening) {
                    SubtitleEngine.stop()
                    stopPlaybackService(context)
                    listening = false
                }
                val manager = context.getSystemService(
                    android.content.Context.MEDIA_PROJECTION_SERVICE,
                ) as android.media.projection.MediaProjectionManager
                projectionLauncher.launch(manager.createScreenCaptureIntent())
            },
            enabled = ready && engineError == null,
            modifier = Modifier.fillMaxWidth().height(48.dp),
        ) {
            Text("开始字幕（设备播放内录）", fontSize = 15.sp)
        }
        OutlinedButton(onClick = {
            SubtitleEngine.stop()
            listening = false
            onBack()
        }) { Text("返回") }

        if (chinese.isNotBlank() || english.isNotBlank()) {
            Surface(
                shape = MaterialTheme.shapes.medium,
                color = MaterialTheme.colorScheme.surfaceVariant,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        chinese,
                        fontSize = 20.sp,
                        textAlign = TextAlign.Center,
                    )
                    Text(
                        english,
                        fontSize = 12.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                    )
                }
            }
        }
    }
}

private fun stopPlaybackService(context: android.content.Context) {
    try {
        context.stopService(android.content.Intent(
            context, dev.ambient.translate.subtitle.SubtitleCaptureService::class.java))
    } catch (_: Exception) {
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

/**
 * NMT model directory resolution:
 *  1. /data/local/tmp/ambient-models — the P8-era dev override (adb
 *     push) still wins for local experiments.
 *  2. filesDir/models-nmt — installed from the PACKAGED assets on
 *     first run, so a plain APK install has working translation with
 *     no external files (the shipped models are actually used).
 */
internal fun modelDirForNmt(context: android.content.Context): java.io.File? {
    val dev = java.io.File("/data/local/tmp/ambient-models")
    if (dev.isDirectory && dev.resolve("encoder_model.onnx").isFile) return dev
    val dest = java.io.File(context.filesDir, "models-nmt")
    val marker = dest.resolve("vocab.json")
    if (!marker.isFile) {
        dest.mkdirs()
        val needed = listOf(
            "encoder_model.onnx", "decoder_model.onnx",
            "source.spm", "target.spm", "vocab.json",
        )
        for (name in needed) {
            val out = dest.resolve(name)
            if (out.isFile) continue
            context.assets.open("models/$name").use { input ->
                out.outputStream().use { output -> input.copyTo(output) }
            }
        }
    }
    return if (marker.isFile) dest else null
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

        val appContext = LocalContext.current
        LaunchedEffect(Unit) {
            coreStatus = try {
                val v = TranslateEngine.core().contractVersion()
                "rust-core v$v"
            } catch (e: Exception) {
                "rust-core FAILED: ${e.message}"
            }
            nmtStatus = try {
                val dir = modelDirForNmt(appContext)
                if (dir != null) {
                    TranslateEngine.initializeNmt(dir)
                    "nmt: ready ${OnnxNmtEngine.modelLoadMs}ms"
                } else {
                    "nmt: no models (neither dev dir nor assets)"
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
                        withContext(kotlinx.coroutines.Dispatchers.Main) {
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
