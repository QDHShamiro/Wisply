import { h, icon } from "../dom";
import { T } from "../text";
import { joined, soundKind } from "./phone-logic";
import { speech } from "./phone-net";

const SOUND_MAX = 8 * 1024 * 1024;
const TALK_MAX_MS = 10 * 60_000;
/// In a few words the model can mistake the language, there the one of the phone helps.
const SHORT_MS = 4000;

type Field = HTMLInputElement | HTMLTextAreaElement;

/// Speaking into a field: the PC writes down what was said, the user reads it and sends it.
export function mic(field: Field, note: HTMLElement): HTMLElement {
  const label = h("span", {}, T.phone.voice.speak);
  const button = h("button", { type: "button", class: "ph-mic" }, icon("mic") as unknown as Node, label) as HTMLButtonElement;
  const hear = async (sound: Blob, kind: string, ms: number) => {
    if (!kind) return void (note.textContent = T.phone.failed);
    if (sound.size > SOUND_MAX) return void (note.textContent = T.phone.voice.long);
    note.textContent = T.phone.voice.work;
    button.disabled = true;
    const got = await speech(sound, kind, ms && ms < SHORT_MS ? navigator.language.slice(0, 2).toLowerCase() : "");
    button.disabled = false;
    note.textContent = got.text ? "" : (got.error ?? T.phone.failed);
    if (got.text) {
      field.value = joined(field.value, got.text);
      field.dispatchEvent(new Event("input"));
    }
  };
  const live = window.isSecureContext && !!navigator.mediaDevices?.getUserMedia && typeof MediaRecorder !== "undefined";
  if (!live) {
    // Without HTTPS a browser gives no microphone, but the phone's own recorder can hand over a file.
    const file = h("input", { type: "file", accept: "audio/*", capture: true, hidden: true }) as HTMLInputElement;
    file.addEventListener("change", () => {
      const sound = file.files?.[0];
      file.value = "";
      if (sound) void hear(sound, soundKind(sound.type, sound.name), 0);
    });
    button.addEventListener("click", () => file.click());
    return h("span", { class: "ph-micbox" }, button, file);
  }
  let rec: MediaRecorder | null = null;
  button.addEventListener("click", async () => {
    if (rec) return rec.stop();
    let sound: MediaStream;
    try {
      sound = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      return void (note.textContent = T.phone.voice.denied);
    }
    const parts: Blob[] = [];
    const since = Date.now();
    const own = new MediaRecorder(sound, { audioBitsPerSecond: 32_000 });
    const limit = window.setTimeout(() => own.stop(), TALK_MAX_MS);
    rec = own;
    own.addEventListener("dataavailable", (e) => parts.push(e.data));
    own.addEventListener("stop", () => {
      clearTimeout(limit);
      rec = null;
      for (const t of sound.getTracks()) t.stop();
      button.classList.remove("on");
      label.textContent = T.phone.voice.speak;
      void hear(new Blob(parts, { type: own.mimeType }), soundKind(own.mimeType), Date.now() - since);
    });
    own.start();
    button.classList.add("on");
    label.textContent = T.phone.voice.stop;
    note.textContent = T.phone.voice.record;
  });
  return h("span", { class: "ph-micbox" }, button);
}

/// Reads a text aloud with the phone's own voice, null where a browser has none.
export function aloud(text: () => string): HTMLElement | null {
  if (typeof speechSynthesis === "undefined") return null;
  const button = h("button", { type: "button" }, T.phone.voice.aloud);
  const quiet = () => (button.textContent = T.phone.voice.aloud);
  button.addEventListener("click", () => {
    const mine = button.textContent === T.phone.voice.quiet;
    speechSynthesis.cancel();
    if (mine) return void quiet();
    const words = text().trim();
    if (!words) return;
    const say = new SpeechSynthesisUtterance(words.slice(0, 3000));
    say.onend = say.onerror = quiet;
    button.textContent = T.phone.voice.quiet;
    speechSynthesis.speak(say);
  });
  return button;
}
