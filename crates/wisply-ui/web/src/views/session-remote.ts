import { call } from "../api";
import { h, mount } from "../dom";
import { T } from "../text";

type Link = { link: string; qr: string | null; phones: string[] };
const W = T.remote;

/** A session on the phone: the code pairs the phone the first time and opens this session. */
export function remote(id: string, name: string): void {
  const body = h("div", { class: "ses-far", role: "status" }, h("p", { class: "faint" }, W.asks));
  const box = h(
    "dialog",
    { class: "ses-keys", "aria-label": W.title, onclick: (e: Event) => e.target === box && box.close(), onclose: () => box.remove() },
    h("div", {}, h("h2", {}, W.title), h("p", { class: "faint ellipsis" }, name), body, h("button", { type: "button", onclick: () => box.close() }, T.sessions.close)),
  ) as HTMLDialogElement;
  document.body.append(box);
  box.showModal();
  void ask(id).then(
    (got) => mount(body, ...shown(got)),
    (e: Error) => mount(body, h("p", { class: "error" }, e.message)),
  );
}

async function ask(id: string): Promise<Link> {
  const r = await call(["remote", id, "--json"]);
  if (r.code !== 0) throw new Error(r.out.replace(/^err: /, "").replace(" -> try: ", ". "));
  return JSON.parse(r.out) as Link;
}

function shown({ link, qr, phones }: Link): HTMLElement[] {
  const copy = h("button", { type: "button", class: "primary" }, W.copy);
  copy.addEventListener("click", async () => {
    await navigator.clipboard.writeText(link);
    copy.textContent = W.copied;
  });
  return [
    h("p", {}, W.scan),
    ...(qr ? [h("img", { src: qr, alt: W.code })] : []),
    h("div", { class: "row" }, copy),
    h("p", { class: "faint" }, W.once),
    ...(phones.length ? [h("p", { class: "faint" }, W.phones(phones))] : []),
  ];
}
