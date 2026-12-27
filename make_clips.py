"""Creates the six announcements. Edit the wording, then run:
   python make_clips.py <path to kokoro-en-v0_19 folder>   (needs sherpa-onnx, soundfile, numpy)"""
import sys, numpy as np, sherpa_onnx, soundfile as sf

CLIPS = [  # file, speed, chimes, text
 ("1_thirty_minutes", 0.95, 1, "Attention, Lee Lee Shoppers. Lee Lee International Supermarket will be closing in thirty minutes. Please enjoy the rest of your shopping. Thank you!"),
 ("2_fifteen_minutes", 1.00, 1, "Lee Lee Shoppers, we will be closing in fifteen minutes. Please begin to finish up your shopping. Thank you."),
 ("3_ten_minutes", 1.05, 2, "Attention, Lee Lee Shoppers. Only ten minutes until closing. Please gather your last items, and head toward the checkout."),
 ("4_five_minutes", 1.12, 2, "Lee Lee Shoppers, we close in five minutes! Please bring your items to the checkout now."),
 ("5_now_closed", 1.15, 3, "Attention, Lee Lee Shoppers! The store is now closed. Please go to the checkout immediately. Thank you for shopping with us."),
 ("6_final_call", 1.18, 3, "Final call, Lee Lee Shoppers! We are closed. Please stop shopping, and pay for your items right now, so our team can go home. Thank you, and good night."),
]
m = sys.argv[1]
tts = sherpa_onnx.OfflineTts(sherpa_onnx.OfflineTtsConfig(model=sherpa_onnx.OfflineTtsModelConfig(
    kokoro=sherpa_onnx.OfflineTtsKokoroModelConfig(model=f"{m}/model.onnx", voices=f"{m}/voices.bin",
        tokens=f"{m}/tokens.txt", data_dir=f"{m}/espeak-ng-data"), num_threads=2)))

def chime(rate, count):
    parts = []
    for _ in range(count):
        for hz in (880, 660):
            t = np.arange(int(rate * 0.32)) / rate
            env = np.minimum(1, t / 0.01) * np.exp(-t * 7)
            parts.append(0.45 * env * np.sin(2 * np.pi * hz * t))
    return np.concatenate(parts)

for name, speed, chimes, text in CLIPS:
    a = tts.generate(text, sid=1, speed=speed)
    v = np.array(a.samples)
    v *= 0.92 / np.abs(v).max()
    gap = np.zeros(int(a.sample_rate * 0.3))
    out = np.concatenate([gap, chime(a.sample_rate, chimes), gap, v, gap])
    sf.write(f"dist/audio/{name}.wav", out, a.sample_rate, subtype="PCM_16")
    print(name, f"{len(out)/a.sample_rate:.1f}s")
