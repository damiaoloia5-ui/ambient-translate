// C ABI host for the CT2 translator (shared library).
//
// Exposes JSON-in/JSON-out over a stable C interface so the Rust
// broker embeds inference via FFI (no process spawn, no IPC hop; the
// broker executable doubles as the browser native-messaging host).
// All entry points catch C++ exceptions and report errors via
// JSON envelopes — nothing throws across the boundary.

#include <cstring>
#include <memory>
#include <string>

#define CT2HOST_BUILDING
#include "ct2host.h"
#include "worker_core.h"

using worker_core::worker_translate_json;

#include <ctranslate2/translator.h>
#include <nlohmann/json.hpp>

using json = nlohmann::json;

struct Ct2Host {
  ctranslate2::Translator translator;
  explicit Ct2Host(const std::string& model_dir)
      : translator(model_dir, ctranslate2::Device::CPU, ctranslate2::ComputeType::INT8) {}
};

extern "C" {

ct2h_t ct2h_open(const char* model_dir) {
  try {
    return static_cast<ct2h_t>(new Ct2Host(model_dir));
  } catch (...) {
    return nullptr;
  }
}

void ct2h_close(ct2h_t host) {
  delete static_cast<Ct2Host*>(host);
}

char* ct2h_string_dup(const char* s) {
  const size_t n = std::strlen(s) + 1;
  char* out = static_cast<char*>(malloc(n));
  if (out) std::memcpy(out, s, n);
  return out;
}

void ct2h_free_string(char* s) {
  free(s);
}

const char* ct2h_translate(ct2h_t host, const char* request_json) {
  static thread_local std::string buffer;
  try {
    Ct2Host* h = static_cast<Ct2Host*>(host);
    if (!h || !request_json) {
      buffer = R"({"type":"error","message":"invalid handle"})";
      return ct2h_string_dup(buffer.c_str());
    }
    const json req = json::parse(request_json);
    buffer = worker_translate_json(h->translator, req).dump();
  } catch (const std::exception& e) {
    buffer = json{{"type", "error"}, {"message", e.what()}}.dump();
  } catch (...) {
    buffer = R"({"type":"error","message":"unknown"})";
  }
  return ct2h_string_dup(buffer.c_str());
}

}  // extern "C"
