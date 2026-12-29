#include "c-api.h"
#include "onnxruntime_cxx_api.h"
#include <algorithm>
#include <fcntl.h>
#include <filesystem>
#include <io.h>
#include <iostream>
#include <string_view>
#include <thread>
#include <vector>

static std::string_view language(std::string_view label) {
    if (label.size() >= 4 && label.substr(0, 2) == "<|" && label.substr(label.size() - 2) == "|>")
        label = label.substr(2, label.size() - 4);
    if (label == "yue") return "zh";
    if (label == "zh" || label == "en" || label == "ja" || label == "ko") return label;
    return "auto";
}

int wmain(int argc, wchar_t **argv) {
    if (argc != 5) return 1;
    _setmode(_fileno(stdin), _O_BINARY);
    const std::filesystem::path path(argv[1]);
    const auto model = path.u8string();
    const auto source = std::filesystem::path(argv[2]).u8string();
    const bool gpu = std::wstring_view(argv[3]) == L"directml";
    const bool reazon = std::wstring_view(argv[4]) == L"reazon";
    SherpaOnnxOfflineRecognizerConfig config{};
    config.feat_config = {16000, 80};
    config.decoding_method = "greedy_search";
    config.model_config.provider = gpu ? "directml" : "cpu";
    config.model_config.num_threads = std::clamp(std::thread::hardware_concurrency() / 2, 1u, 4u);
    std::string tokens, decoder, joiner;
    if (reazon) {
        const auto dir = path.parent_path();
        tokens = (dir / "tokens.txt").u8string();
        decoder = (dir / "decoder-epoch-99-avg-1.onnx").u8string();
        joiner = (dir / "joiner-epoch-99-avg-1.onnx").u8string();
        config.model_config.tokens = tokens.c_str();
        config.model_config.transducer = {model.c_str(), decoder.c_str(), joiner.c_str()};
    } else {
        if (gpu && model.find(".int8.onnx") != std::string::npos)
            config.model_config.provider = "directml:sense-int8-dml.cfg";
        config.model_config.tokens = "tokens.txt";
        config.model_config.sense_voice.model = model.c_str();
        config.model_config.sense_voice.language = source.c_str();
        config.model_config.sense_voice.use_itn = 1;
    }
    Ort::Env env(ORT_LOGGING_LEVEL_ERROR);
    env.DisableTelemetryEvents();
    const auto *recognizer = SherpaOnnxCreateOfflineRecognizer(&config);
    if (!recognizer) {
        std::cout << (gpu ? "-DirectML 听写初始化失败，请检查显卡驱动和模型，或选择 CPU"
                          : "-无法加载听写模型或词表") << std::endl;
        return 1;
    }
    std::cout << "+ready" << std::endl;
    std::vector<float> audio;
    int32_t count;
    while (std::cin.read(reinterpret_cast<char *>(&count), sizeof(count))) {
        if (count <= 0 || count > 30 * 16000) break;
        // ReazonSpeech K2 pads both ends by 0.9 s. Keep the original subtitle clock.
        const int pad = reazon ? 14400 : 0;
        audio.assign(count + 2 * pad, 0.0f);
        if (!std::cin.read(reinterpret_cast<char *>(audio.data() + pad), count * sizeof(float))) break;
        const auto *stream = SherpaOnnxCreateOfflineStream(recognizer);
        SherpaOnnxAcceptWaveformOffline(stream, 16000, audio.data(), count + 2 * pad);
        SherpaOnnxDecodeOfflineStream(recognizer, stream);
        const auto *result = SherpaOnnxGetOfflineStreamResult(stream);
        if (result) {
            std::string text = result->text ? result->text : "";
            std::replace(text.begin(), text.end(), '\r', ' ');
            std::replace(text.begin(), text.end(), '\n', ' ');
            std::cout << '+' << (reazon ? "ja" : language(result->lang ? result->lang : "")) << '\t' << text << std::endl;
            SherpaOnnxDestroyOfflineRecognizerResult(result);
        } else {
            std::cout << "-听写识别失败" << std::endl;
        }
        SherpaOnnxDestroyOfflineStream(stream);
    }
    SherpaOnnxDestroyOfflineRecognizer(recognizer);
}
