import { hilog } from '@kit.PerformanceAnalysisKit';
import { fileIo } from '@kit.CoreFileKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { contractVersion, spmLoad, spmInfo, spmEncode, spmDecode, spmFree } from 'libambient_napi.so';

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

@Entry
@Component
struct Index {
  @State state: SubtitleState = SubtitleState.Ready;
  @State statusLine: string = '播放英文内容后，点击“开始字幕”';
  @State coreCheck: string = '核心自检运行中…';

  aboutToAppear(): void {
    this.runCoreCheck();
  }

  async runCoreCheck(): Promise<void> {
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        this.coreCheck = '核心自检：无法获取上下文';
        return;
      }
      const bytes = await ctx.resourceManager.getRawFileContent('models/source.spm');
      const sandboxPath = `${ctx.filesDir}/source.spm`;
      const file = fileIo.openSync(sandboxPath, fileIo.OpenMode.READ_WRITE | fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC);
      fileIo.writeSync(file.fd, bytes.buffer);
      fileIo.closeSync(file);
      const handle = spmLoad(sandboxPath);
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
