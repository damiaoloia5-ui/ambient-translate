import { hilog } from '@kit.PerformanceAnalysisKit';
import { fileIo } from '@kit.CoreFileKit';
import { http } from '@kit.NetworkKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { common, abilityAccessCtrl } from '@kit.AbilityKit';
import { window } from '@kit.ArkUI';
import { smokeSetup, contractVersion, asrReset, asrTranscript, mslProbe, spmLoad, spmInfo, spmEncode, spmEncodePieces, spmDecode, spmFree, nmtInit, nmtTranslateAsync, nmtFetch, asrInit, asrFeedWavAsync, asrFetch } from 'libambient_napi.so';
import { NmtEngine } from '../nmt/NmtEngine';
import { MicSource } from '../audio/MicSource';

enum SubtitleState {
  Ready,
  Preparing,
  Listening
}

function stateText(s: SubtitleState): string {
  switch (s) {
    case SubtitleState.Ready:
      return '准备就绪';
    case SubtitleState.Preparing:
      return '正在初始化…';
    case SubtitleState.Listening:
      return '正在监听声音';
    default:
      return '';
  }
}

const FIXTURE = 'The compiler emits warnings for unused variables.';
/** HOS-CORE-01 desktop reference (cargo test -p ambient-napi-ohos
 * --test hos_core_reference). */
const EXPECT_IDS = '19,8829,961,1425,7309,12,14852,11,17070,12706,6,2';
const EXPECT_INFO = '{"eosId":2,"unkId":0,"vocabSize":32000}';
/** Desktop fp32-ONNX reference (padded protocol, identical to the
 * device engine): 汇编者发布未使用变量的警告 。 */
const HOS_NMT_BASELINE = '汇编者发布未使用变量的警告 。';

@Entry
@Component
struct Index {
  @State state: SubtitleState = SubtitleState.Ready;
  @State statusLine: string = '播放英文内容后，点击“开始字幕”';
  @State coreCheck: string = '核心自检运行中…';
  @State nmtCheck: string = '翻译自检等待中…';
  @State asrCheck: string = '识别自检等待中…';

  aboutToAppear(): void {
    // Smoke-model drop zone via Rust chmod (ArkTS fs has none):
    // shell pushes models in with `hdc file send` after first launch.
    try {
      const c = this.getUIContext().getHostContext();
      if (c !== undefined) {
        smokeSetup(c.filesDir);
      }
    } catch (e) {
      hilog.error(0x0000, 'AmbientTag', 'smokeSetup: %{public}s', JSON.stringify(e));
    }
    this.runCoreCheck();
  }

  private async copyRawfile(ctx: common.Context, name: string): Promise<string> {
    const bytes = await ctx.resourceManager.getRawFileContent(`models/${name}`);
    const path = `${ctx.filesDir}/${name}`;
    const file = fileIo.openSync(path, fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
    // writeSync may write PARTIALLY (observed: 288 bytes short on a
    // 2MB model — a truncated .ms then fails native build). Loop in
    // 1 MiB chunks until every byte is durably written.
    const u8 = new Uint8Array(bytes.buffer ?? bytes);
    const CHUNK = 1 << 20;
    let off = 0;
    while (off < u8.length) {
      const len = Math.min(CHUNK, u8.length - off);
      const written = fileIo.writeSync(file.fd, u8.buffer, { offset: off, length: len });
      if (written <= 0) {
        fileIo.closeSync(file);
        throw new Error(`copy stalled at ${off}/${u8.length} for ${name}`);
      }
      off += written;
    }
    fileIo.closeSync(file);
    if (off !== u8.length) {
      throw new Error(`copy mismatch ${off}/${u8.length} for ${name}`);
    }
    return path;
  }


  /** First-run model delivery (product shape): download from the
   * local harness server into files/push, chunk-written (whole-file
   * JS buffers froze the app post-reboot; single writeSync was
   * observed truncating 288 bytes). Sizes verified after write. */
  private async ensureModel(ctx: common.Context, name: string, size: number, base: string): Promise<void> {
    const dir = `${ctx.filesDir}/push`;
    const path = `${dir}/${name}`;
    try {
      const st = fileIo.statSync(path);
      if (st.size === size) {
        return;
      }
    } catch {
      // not present: download below
    }
    // Ranged chunk download: whole-file ARRAY_BUFFER responses die at
    // ~200MB in the app heap (error 2300023); 8 MiB Range requests
    // append cleanly and keep the main thread responsive.
    const CHUNK = 2 * 1024 * 1024;
    const file = fileIo.openSync(path, fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
    let off = 0;
    while (off < size) {
      const end = Math.min(off + CHUNK, size) - 1;
      const session = http.createHttp();
      try {
        const resp = await session.request(`${base}/${name}`, {
          method: http.RequestMethod.GET,
          header: { 'Range': `bytes=${off}-${end}` } as Record<string, string>,
          expectDataType: http.HttpDataType.ARRAY_BUFFER,
          usingCache: false,
          connectTimeout: 15000,
          readTimeout: 120000,
        });
        const buf = resp.result as ArrayBuffer;
        if (resp.responseCode !== 206 || buf.byteLength !== end - off + 1) {
          throw new Error(`chunk ${off}-${end} code ${resp.responseCode} len ${buf.byteLength}`);
        }
        const u8 = new Uint8Array(buf);
        let w = 0;
        while (w < u8.length) {
          // writeSync offset is the FILE position (not buffer): each
          // chunk writes at its own cursor — overwriting byte 0 every
          // chunk left a 2MB file after all chunks.
          const written = fileIo.writeSync(file.fd, u8.buffer, { offset: off + w, length: u8.length - w });
          if (written <= 0) {
            throw new Error(`write stalled ${name}@${off + w}`);
          }
          w += written;
        }
        off += buf.byteLength;
      } finally {
        session.destroy();
      }
      await new Promise<void>((res): void => { setTimeout(res, 0); });
    }
    fileIo.closeSync(file);
    const st2 = fileIo.statSync(path);
    if (st2.size !== size) {
      throw new Error(`final size ${st2.size} != ${size} for ${name}`);
    }
    hilog.info(0x0000, 'AmbientTag', 'model %{public}s downloaded %{public}d', name, off);
  }

  /** HOS-NMT-SMOKE: full on-device translation via the Rust engine
   * (MindSpore NDK C API) compared to the desktop baseline. */
  async runNmtCheck(): Promise<void> {
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        this.nmtCheck = '翻译自检：无法获取上下文';
        return;
      }
      const t0 = Date.now();
      const initErr: string = nmtInit(`${ctx.filesDir}/push`, 1);
      const initMs = Date.now() - t0;
      if (initErr !== '' && initErr !== 'already') {
        this.nmtCheck = `翻译自检：引擎初始化失败 ${initErr}`;
        hilog.error(0x0000, 'AmbientTag', 'nmtInit failed: %{public}s', initErr);
        return;
      }
      const t1 = Date.now();
      const job: number = nmtTranslateAsync(FIXTURE);
      let zh = '';
      const fetchOnce = (): void => {
        const r: string = nmtFetch(String(job));
        if (r === '') {
          setTimeout(fetchOnce, 500);
          return;
        }
        const inferMs = Date.now() - t1;
        zh = r.slice(1);
        this.finishNmt(zh, initMs, inferMs);
      };
      setTimeout(fetchOnce, 500);
      this.runAsrCheck(ctx);
      return;
    } catch (err) {
      const e = err as BusinessError;
      this.nmtCheck = `翻译自检异常：${e.message}`;
      hilog.error(0x0000, 'AmbientTag', 'nmt check failed: %{public}s', e.message ?? '');
    }
  }

  finishNmt(zh: string, initMs: number, inferMs: number): void {
    const ok = zh === HOS_NMT_BASELINE;
    this.nmtCheck = `翻译自检${ok ? '通过' : '失败'}：init${initMs}ms 译${inferMs}ms “${zh.slice(0, 24)}”`;
    hilog.info(0x0000, 'AmbientTag',
      'HOS-NMT-SMOKE init=%{public}dms infer=%{public}dms zh=%{public}s match=%{public}s',
      initMs, inferMs, zh, ok.toString());
  }

  /** HOS-ASR-SMOKE: fixture WAV -> fbank -> zipformer -> transcript. */
  runAsrCheck(ctx: common.Context): void {
    // Smoke models are PRE-PUSHED into the sandbox via hdc (the JS
    // copy of a 262MB rawfile repeatedly froze/killed the app; the
    // product will stream models at first-run instead of rawfiles).
    setTimeout(() => {
      const t0 = Date.now();
      const job: number = asrFeedWavAsync(`${ctx.filesDir}/push/p10_test_en.wav`);
      const poll = (): void => {
        const r: string = asrFetch(String(job));
        if (r === '') {
          setTimeout(poll, 800);
          return;
        }
        const ms = Date.now() - t0;
        if (r.startsWith('\u0003')) {
          this.asrCheck = `识别自检失败：${r.slice(1).slice(0, 40)}`;
          hilog.error(0x0000, 'AmbientTag', 'HOS-ASR-SMOKE err %{public}s', r.slice(1));
          return;
        }
        const text = r.slice(1);
        this.asrCheck = `识别自检：${ms}ms “${text.slice(0, 40)}”`;
        hilog.info(0x0000, 'AmbientTag', 'HOS-ASR-SMOKE %{public}dms text=%{public}s', ms, text);
        // HOS-PIPELINE-01: feed the ASR transcript straight into the
        // NMT — the full audio→识别→翻译 chain on real models.
        if (text.length > 3) {
          const t1 = Date.now();
          const job2: number = nmtTranslateAsync(text);
          const poll2 = (): void => {
            const r2: string = nmtFetch(String(job2));
            if (r2 === '') {
              setTimeout(poll2, 600);
              return;
            }
            const zh = r2.slice(1);
            const ok = zh.length > 0;
            hilog.info(0x0000, 'AmbientTag',
              'HOS-PIPELINE-01 asr=%{public}dms nmt=%{public}dms zh=%{public}s ok=%{public}s',
              ms, Date.now() - t1, zh, ok.toString());
          };
          setTimeout(poll2, 600);
        }
      };
      setTimeout(poll, 800);
    }, 500);
  }

  async runCoreCheck(): Promise<void> {
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        this.coreCheck = '核心自检：无法获取上下文';
        return;
      }
      const BASE = 'http://10.0.2.2:8080';
      const MODELS: Array<[string, number]> = [
        ['source.spm', 806435], ['vocab.json', 1617791],
        ['nmt_enc64.ms', 209870000], ['nmt_dec64.ms', 368525344],
        ['zf_encoder.ms', 262562672], ['zf_decoder.ms', 2094768],
        ['zfdec_pre6.ms', 1025408],
        ['zfdec_pre9.ms', 1043448],
        ['zfdec_pre11.ms', 1043832],
        ['zfdec_pre12.ms', 2094768],
        ['zf_joiner.ms', 1026972], ['tokens.txt', 5048],
        ['p10_test_en.wav', 196686],
        ['op_conv1d.ms', 3147504],
        ['op_gemm2d.ms', 808],
      ];
      this.nmtCheck = '模型检查中…';
      for (const entry2 of MODELS) {
        const name = entry2[0];
        const size = entry2[1];
        try {
          await this.ensureModel(ctx, name, size, BASE);
        } catch (e2) {
          this.nmtCheck = `模型下载失败：${name}`;
          const be = e2 as BusinessError;
          hilog.error(0x0000, 'AmbientTag', 'model dl fail %{public}s: %{public}d %{public}s', name, be.code ?? -1, be.message ?? '');
          return;
        }
      }
      const spmPath = `${ctx.filesDir}/push/source.spm`;
      const handle = spmLoad(spmPath);
      if (handle === 0) {
        this.coreCheck = '核心自检：模型加载失败';
        return;
      }
      const info = spmInfo(handle);
      const ids = spmEncode(handle, FIXTURE, true);
      const idsText = ids.join(',');
      const round = spmDecode(handle, ids);
      const ok = info === EXPECT_INFO && idsText === EXPECT_IDS && round === FIXTURE;
      this.coreCheck = `核心自检${ok ? '通过' : '失败'}：` +
        `合约v${contractVersion()} ${info} ` +
        `往返${round === FIXTURE ? '一致' : '不一致'}`;
      hilog.info(0x0000, 'AmbientTag', 'HOS-CORE-01 info=%{public}s ids=%{public}s round=%{public}s ok=%{public}s',
        info, idsText, round, ok.toString());
      spmFree(handle);
      this.runNmtCheck();
    } catch (err) {
      const e = err as BusinessError;
      this.coreCheck = `核心自检异常：${e.message}`;
      hilog.error(0x0000, 'AmbientTag', 'core check failed: %{public}s', e.message ?? '');
    }
  }

  toggle(): void {
    if (this.state === SubtitleState.Listening) {
      this.stopLive();
      this.state = SubtitleState.Ready;
      this.statusLine = '已停止。再次点击“开始字幕”重新开始';
      return;
    }
    this.state = SubtitleState.Preparing;
    this.startLive();
  }

  // ---- live pipeline: mic -> ASR (streaming) -> translate delta -> 字幕
  private mic?: MicSource;
  @State liveZh: string = '';
  @State liveEn: string = '';
  private lastTranslatedLen = 0;
  private nmtJob: number = 0;
  private transcribing = false;

  startLive(): void {
    this.liveZh = '';
    this.liveEn = '';
    this.lastTranslatedLen = 0;
    asrReset();
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      this.state = SubtitleState.Ready;
      this.statusLine = '无法获取上下文，请重试';
      return;
    }
    // MICROPHONE is user_grant: runtime request before capture (the
    // capturer fails with 'system error' when ungranted).
    const atManager = abilityAccessCtrl.createAtManager();
    atManager.requestPermissionsFromUser(ctx, ['ohos.permission.MICROPHONE']).then((res) => {
      let granted = false;
      for (const r of res.authResults) {
        if (r === 0) {
          granted = true;
        }
      }
      if (!granted) {
        this.state = SubtitleState.Ready;
        this.statusLine = '需要麦克风权限才能识别字幕，请在设置中允许';
        return;
      }
      this.launchMic();
    }).catch((e: BusinessError) => {
      this.state = SubtitleState.Ready;
      this.statusLine = `权限请求失败：${(e.message ?? '').slice(0, 30)}`;
    });
  }

  private launchMic(): void {
    const mic = new MicSource();
    this.mic = mic;
    this.state = SubtitleState.Listening;
    this.statusLine = '正在监听声音，对着麦克风播放英文内容';
    // keep the screen awake while listening (subtitles must stay
    // visible during playback)
    try {
      window.getLastWindow(this.getUIContext().getHostContext())
        .then((w: window.Window) => w.setWindowKeepScreenOn(true));
    } catch {
      // benign on window race
    }
    mic.start(
      (_newTokens: number) => {
        // tokens arrived: update the English line, translate the delta
        this.liveEn = asrTranscript();
        this.translateDelta();
      },
      (msg: string) => {
        hilog.error(0x0000, 'AmbientTag', 'mic: %{public}s', msg);
        this.state = SubtitleState.Ready;
        this.statusLine = `无法采集声音：${msg.slice(0, 40)}`;
      },
    );
  }

  stopLive(): void {
    this.mic?.stop();
    this.mic = undefined;
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx !== undefined) {
        window.getLastWindow(ctx).then((w: window.Window) => w.setWindowKeepScreenOn(false));
      }
    } catch {
      // benign on window race
    }
    this.statusLine = this.liveZh.length > 0
      ? `已停止。本次共识别 ${this.liveEn.trim().split(/\s+/).length} 词` : '已停止';
  }

  /** Translate the transcript GROWTH (word-aligned deltas keep the
   * NMT input short: the [1,64] model can't take the whole text). */
  translateDelta(): void {
    if (this.transcribing) {
      return;
    }
    const full = this.liveEn;
    // translate from the last completed WORD (space boundary after
    // what we already sent)
    let start = this.lastTranslatedLen;
    while (start > 0 && start < full.length && full[start - 1] !== ' ') {
      start -= 1;
    }
    const delta = full.slice(start).trim();
    if (delta.length < 2) {
      return;
    }
    this.transcribing = true;
    this.nmtJob = nmtTranslateAsync(delta);
    const poll = (): void => {
      const r: string = nmtFetch(String(this.nmtJob));
      if (r === '') {
        setTimeout(poll, 500);
        return;
      }
      this.transcribing = false;
      if (r.startsWith('\u0001')) {
        const zh = r.slice(1);
        this.liveZh = this.liveZh + zh;
        this.lastTranslatedLen = full.length;
      }
    };
    setTimeout(poll, 500);
  }

  build() {
    Column({ space: 16 }) {
      Text('Ambient Translate')
        .fontSize(26)
        .fontWeight(FontWeight.Bold)
        .margin({ top: 48 })
      Text(this.coreCheck)
        .fontSize(12)
        .fontColor('#2e7d32')
        .padding(8)
      Text(this.nmtCheck)
        .fontSize(12)
        .fontColor('#1565c0')
        .padding(8)
      Text(this.asrCheck)
        .fontSize(12)
        .fontColor('#6a1b9a')
        .padding(8)
      Text(this.statusLine)
        .fontSize(14)
        .fontColor('#666666')
      Button(this.state === SubtitleState.Listening ? '停止字幕' : '开始字幕')
        .fontSize(18)
        .width('70%')
        .height(48)
        .margin({ top: 24 })
        .onClick(() => this.toggle())
      Row({ space: 8 }) {
        Circle({ width: 10, height: 10 })
          .fill(this.state === SubtitleState.Listening ? '#2e7d32' : '#9e9e9e')
        Text(stateText(this.state))
          .fontSize(14)
      }
      .margin({ top: 8 })
      if (this.state === SubtitleState.Listening || this.liveZh.length > 0) {
        Column({ space: 6 }) {
          Text(this.liveZh)
            .fontSize(20)
            .fontColor('#1a1a1a')
            .textAlign(TextAlign.Center)
            .padding(12)
          Text(this.liveEn)
            .fontSize(12)
            .fontColor('#888888')
            .textAlign(TextAlign.Center)
        }
        .padding(12)
        .backgroundColor('#f5f5f5')
        .borderRadius(12)
        .margin({ top: 16 })
      }
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Center)
  }
}
