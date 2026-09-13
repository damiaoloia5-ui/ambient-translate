// CTranslate2 inference worker (docs/03: private child process,
// 4-byte little-endian length + JSON framing on stdin/stdout).
//
// Protocol:
//   -> {"type":"hello","protocolMajor":1}
//   <- {"type":"capabilities","providerId":...,"languages":[...],...}
//   -> {"type":"translate","requestId":"...","runs":[{"id":"...","tokens":["▁Run",...]}, ...]}
//   <- {"type":"result","requestId":"...","runs":[{"id":"...","outputTokens":[...]}, ...]}
//   <- {"type":"error","requestId":...,"message":...}
//
// Tokens are SentencePiece piece strings; the CT2 model carries its own
// shared vocabulary. The worker never sees raw user text or restore
// tables — only tokens (docs/03: provider receives prepared runs only).

#include <cassert>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

#include <ctranslate2/translator.h>
#include <nlohmann/json.hpp>

using json = nlohmann::json;

namespace {

// stdin/stdout carry BINARY length-framed JSON: switch the CRT away
// from Windows text mode, where byte 0x1A in a frame length would be
// interpreted as EOF (frame size 0x1A61 = 6753 hit exactly this).
void set_binary_stdio() {
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
  _setmode(_fileno(stderr), _O_BINARY);
}

bool read_framed(std::istream& in, std::string& out) {
  uint32_t len = 0;
  in.read(reinterpret_cast<char*>(&len), 4);
  std::cerr << "worker: header read gcount=" << in.gcount() << " len=" << len << std::endl;
  if (in.gcount() != 4) return false;
  if (len == 0 || len > (64u << 20)) return false;
  out.resize(len);
  in.read(out.data(), len);
  return in.gcount() == static_cast<std::streamsize>(len);
}

void write_framed(std::ostream& out, const json& msg) {
  const std::string data = msg.dump();
  const uint32_t len = static_cast<uint32_t>(data.size());
  out.write(reinterpret_cast<const char*>(&len), 4);
  out.write(data.data(), len);
  out.flush();
}

struct Worker {
  ctranslate2::Translator translator;

  explicit Worker(const std::string& model_dir)
      : translator(model_dir, ctranslate2::Device::CPU, ctranslate2::ComputeType::INT8) {}

  json handle_translate(const json& req) {
    ctranslate2::TranslationOptions options;
    options.beam_size = 1;  // greedy baseline
    options.max_decoding_length = 512;
    options.return_scores = false;

    std::vector<std::vector<std::string>> batch;
    std::vector<std::string> ids;
    for (const auto& run : req.at("runs")) {
      ids.push_back(run.at("id").get<std::string>());
      std::vector<std::string> tokens = run.at("tokens").get<std::vector<std::string>>();
      batch.push_back(std::move(tokens));
    }
    if (batch.empty()) {
      return json{{"type", "error"}, {"requestId", req.value("requestId", "")},
                  {"message", "empty batch"}};
    }

    // Per-run token cap and total-token sub-batching: very large
    // single requests are rejected; oversized batches are translated
    // in bounded sub-batches (the worker process has proven unstable
    // above ~1k tokens per batch on this runtime).
    const size_t kMaxRunTokens = 512;
    const size_t kMaxBatchTokens = 512;
    for (const auto& toks : batch) {
      if (toks.size() > kMaxRunTokens) {
        return json{{"type", "error"}, {"requestId", req.value("requestId", "")},
                    {"message", "run exceeds maxInputTokens (" + std::to_string(toks.size()) + ")"}};
      }
    }

    json runs_out = json::array();
    size_t i = 0;
    while (i < batch.size()) {
      std::vector<std::vector<std::string>> sub;
      std::vector<size_t> sub_idx;
      size_t tokens_in_sub = 0;
      while (i < batch.size()) {
        const size_t n = batch[i].size();
        if (!sub.empty() && tokens_in_sub + n > kMaxBatchTokens) break;
        tokens_in_sub += n;
        sub_idx.push_back(i);
        sub.push_back(std::move(batch[i]));
        ++i;
      }
      std::cerr << "worker: sub-batch " << sub.size() << " runs, "
                << tokens_in_sub << " tokens" << std::endl;
      const auto results = translator.translate_batch(sub, options);
      std::cerr << "worker: sub-batch done" << std::endl;
      for (size_t k = 0; k < results.size(); ++k) {
        const auto& hyp = results[k].hypotheses.at(0);
        runs_out.push_back(json{{"id", ids[sub_idx[k]]}, {"outputTokens", hyp}});
      }
    }
    return json{{"type", "result"}, {"requestId", req.value("requestId", "")},
                {"runs", std::move(runs_out)}};
  }
};

}  // namespace

int main(int argc, char** argv) {
  if (argc < 2) {
    std::cerr << "usage: ct2-worker <model-dir>" << std::endl;
    return 2;
  }
  set_binary_stdio();
  const std::string model_dir = argv[1];
  try {
    Worker worker(model_dir);

    std::string frame;
    bool hello_seen = false;
    while (read_framed(std::cin, frame)) {
      json req;
      try {
        req = json::parse(frame);
      } catch (const std::exception& e) {
        write_framed(std::cout, json{{"type", "error"}, {"message", std::string("bad json: ") + e.what()}});
        continue;
      }
      const std::string type = req.value("type", "");
      std::cerr << "worker: msg type=" << type << " frame=" << frame.size() << std::endl;
      if (type == "hello") {
        if (req.value("protocolMajor", 0) != 1) {
          write_framed(std::cout, json{{"type", "error"}, {"message", "unsupported protocol major"}});
          return 3;
        }
        hello_seen = true;
        write_framed(std::cout, json{
            {"type", "capabilities"},
            {"providerId", "ct2-opus-en-zh"},
            {"languages", json::array({"en", "zh-Hans"})},
            {"offline", true},
            {"supportsContext", false},
            {"supportsStructuredTokens", true},
            {"supportsPartial", false},
            {"maxInputTokens", 512},
            {"maxBatchBytes", 65536},
            {"modelRevision", "opus-mt-en-zh@408d9bc-int8"},
            {"licenseStatus", "APPROVED"}});
        continue;
      }
      if (!hello_seen) {
        write_framed(std::cout, json{{"type", "error"}, {"message", "hello required first"}});
        continue;
      }
      if (type == "health") {
        write_framed(std::cout, json{{"type", "health"}, {"ok", true}});
      } else if (type == "translate") {
        try {
          write_framed(std::cout, worker.handle_translate(req));
        } catch (const std::exception& e) {
          write_framed(std::cout, json{{"type", "error"},
                                       {"requestId", req.value("requestId", "")},
                                       {"message", e.what()}});
        }
      } else if (type == "shutdown") {
        write_framed(std::cout, json{{"type", "bye"}});
        return 0;
      } else {
        write_framed(std::cout, json{{"type", "error"}, {"message", "unknown type"}});
      }
    }
    return 0;
  } catch (const std::exception& e) {
    std::cerr << "fatal: " << e.what() << std::endl;
    write_framed(std::cout, json{{"type", "error"}, {"message", e.what()}});
    return 1;
  }
}
