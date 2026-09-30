import { hilog } from '@kit.PerformanceAnalysisKit';
import { fileIo } from '@kit.CoreFileKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { common } from '@kit.AbilityKit';
import { contractVersion, spmLoad, spmInfo, spmEncode, spmEncodePieces, spmDecode, spmFree, mslProbe } from 'libambient_napi.so';
import { NmtEngine } from '../nmt/NmtEngine';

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

  aboutToAppear(): void {
    this.runCoreCheck();
  }

  private async copyRawfile(ctx: common.Context, name: string): Promise<string> {
    const bytes = await ctx.resourceManager.getRawFileContent(`models/${name}`);
    const path = `${ctx.filesDir}/${name}`;
    const file = fileIo.openSync(path, fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
    fileIo.writeSync(file.fd, bytes.buffer);
    fileIo.closeSync(file);
    return path;
  }

  /** HOS-NMT-SMOKE: real MindSpore inference on-device, compared
   * against the desktop fp32 reference (HOS_NMT_BASELINE). */
  async runNmtCheck(): Promise<void> {
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        this.nmtCheck = '翻译自检：无法获取上下文';
        return;
      }
      const t0 = Date.now();
      const spmPath = await this.copyRawfile(ctx, 'source.spm');
      const handle = spmLoad(spmPath);
      if (handle === 0) {
        this.nmtCheck = '翻译自检：分词模型加载失败';
        return;
      }
      await this.copyRawfile(ctx, 'nmt_decf.ms');
      await this.copyRawfile(ctx, 'nmt_enc.ms');
      await this.copyRawfile(ctx, 'nmt_decf.ms');
      await this.copyRawfile(ctx, 'vocab.json');
      // Native MSL probe FIRST (bypasses the ArkTS binding layer):
      // if this returns, the binding is the hang, not the runtime.
      const probeJ: string = mslProbe(`${ctx.filesDir}/nmt_enc.ms`, 1);
      hilog.info(0x0000, 'AmbientTag', 'MSL_NATIVE_PROBE %{public}s', probeJ);
      this.nmtCheck = `原生探针：${probeJ.slice(0, 90)}`;
      const r: string = mslProbe(`${ctx.filesDir}/nmt_decf.ms`, 1);
      hilog.info(0x0000, 'AmbientTag', 'MSL_OP_DEC %{public}s', r);
      const engine = new NmtEngine(spmLoad, spmEncodePieces);
      await engine.initialize(ctx.filesDir);
      const loadMs = Date.now() - t0;
      const t1 = Date.now();
      const zh = await engine.translate(FIXTURE, handle);
      const inferMs = Date.now() - t1;
      const cjk = zh.split('').filter(c => c >= '\u4e00' && c <= '\u9fff').length;
      const ok = zh === HOS_NMT_BASELINE;
      this.nmtCheck = `翻译自检${ok ? '通过' : (cjk >= 4 ? '部分' : '失败')}：` +
        `加载${loadMs}ms 翻译${inferMs}ms “${zh.slice(0, 24)}”`;
      hilog.info(0x0000, 'AmbientTag',
        'HOS-NMT-SMOKE load=%{public}dms infer=%{public}dms zh=%{public}s match=%{public}s',
        loadMs, inferMs, zh, ok.toString());
    } catch (err) {
      const e = err as BusinessError;
      this.nmtCheck = `翻译自检异常：${e.message}`;
      hilog.error(0x0000, 'AmbientTag', 'nmt check failed: %{public}s', e.message ?? '');
    }
  }

  async runCoreCheck(): Promise<void> {
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        this.coreCheck = '核心自检：无法获取上下文';
        return;
      }
      const spmPath = await this.copyRawfile(ctx, 'source.spm');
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
      this.state = SubtitleState.Ready;
      this.statusLine = '已停止。再次点击“开始字幕”重新开始';
      return;
    }
    this.state = SubtitleState.Preparing;
    // The engine wiring lands with the subtitle pipeline stages; the
    // button/state surface is the product contract from day one.
    setTimeout(() => {
      this.state = SubtitleState.Listening;
      this.statusLine = '正在监听声音，字幕将显示在这里';
    }, 400);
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
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Center)
  }
}
