// Giao diện: mọi dữ liệu và luật xếp lịch nằm ở phía Rust; tệp này chỉ hiển thị và gửi lệnh.
const { invoke } = window.__TAURI__.core;
const DAY_NAMES = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"];

let S = null; // trạng thái do Rust trả về: { data, stats, monthly, next_monday, next_batch, info }
// wiz: trình hướng dẫn đổi ca đang mở, null là đóng.
const ui = { tab: "lich", monday: null, pick: null, explain: null, wiz: null, staff: null, month: null, open: { changes: false, note: false } };

const $ = (sel) => document.querySelector(sel);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function addDays(iso, n) {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10);
}
const dm = (iso) => iso.slice(8, 10) + "." + iso.slice(5, 7);
const dmy = (iso) => dm(iso) + "." + iso.slice(0, 4);
const isRest = (monday, day) => day >= 5 || S.data.holidays.includes(addDays(monday, day));
const vn = (x) => String(x).replace(".", ","); // số thập phân kiểu Việt
const monthLabel = (ym) => `tháng ${ym.slice(5, 7)}/${ym.slice(0, 4)}`;
// Nhãn nút xếp: các tuần còn lại của tháng kế tiếp (tháng tính theo ngày Thứ 2 của tuần).
const batchLabel = () => `Xếp tiếp ${monthLabel(S.next_monday)} (${S.next_batch.length} tuần, ${dm(S.next_monday)} – ${dm(addDays(S.next_batch[S.next_batch.length - 1], 6))})`;
// Một "đợt" (tháng xếp lịch) gồm các tuần trọn vẹn có ngày Thứ 2 nằm trong tháng: từ Thứ 2
// đầu tiên của tháng đến Chủ nhật của tuần cuối, có thể lấn vài ngày sang tháng sau.
function periodOf(ym) {
  const first = ym.slice(0, 7) + "-01";
  let monday = addDays(first, (8 - new Date(first + "T00:00:00Z").getUTCDay()) % 7);
  const from = monday;
  while (addDays(monday, 7).slice(0, 7) === from.slice(0, 7)) monday = addDays(monday, 7);
  return { from, to: addDays(monday, 6) };
}
const periodLabel = (ym) => { const p = periodOf(ym); return `${dmy(p.from)} – ${dmy(p.to)}`; };
// Câu nhắc khi đợt lấn sang tháng sau, ví dụ ca ngày 01.01 tính vào đợt tháng 12.
function periodSpill(ym) {
  const p = periodOf(ym);
  if (p.to.slice(0, 7) === p.from.slice(0, 7)) return "";
  const firstNext = p.to.slice(0, 8) + "01";
  return ` Đợt này kéo sang ${dm(p.to)}, nên ca ${firstNext === p.to ? `ngày ${dm(p.to)}` : `các ngày ${dm(firstNext)} – ${dm(p.to)}`} được tính vào đợt này, không tính vào tháng sau.`;
}
const people = () => [...S.data.ring, ...S.data.sub_only];
// Tuần mà mức giảm định mức đang lưu của một người bắt đầu có hiệu lực ("" nếu chưa ghi mốc).
function reliefFrom(name) {
  const steps = S.data.relief_steps?.[name] || [];
  const last = steps[steps.length - 1];
  return last && last.percent > 0 ? last.from : "";
}
const sameCell = (a, b) => a && b && a.monday === b.monday && a.day === b.day && a.role === b.role && a.idx === b.idx;
const cellName = (c) => {
  const w = S.data.weeks.find((x) => x.monday === c.monday);
  return c.role === "main" ? w.main[c.day] : w.sub[c.day][c.idx];
};
const cellLabel = (c) => `${c.role === "main" ? "Lịch phòng" : "Phụ"}, ${DAY_NAMES[c.day]} ${dm(addDays(c.monday, c.day))}`;

let toastTimer;
function toast(text, isError) {
  const t = $("#toast");
  t.textContent = text;
  t.className = isError ? "err" : "";
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), isError ? 7000 : 3500);
}

function confirmBox(text) {
  return new Promise((resolve) => {
    $("#modal-text").textContent = text;
    $("#modal").hidden = false;
    $("#modal").onclick = (e) => {
      const v = e.target.dataset.modal;
      if (!v) return;
      $("#modal").hidden = true;
      resolve(v === "yes");
    };
  });
}

async function call(cmd, args) {
  try {
    S = await invoke(cmd, args);
    if (S.info) toast(S.info);
    render();
    return true;
  } catch (e) {
    toast(String(e), true);
    return false;
  }
}

// ---------- Lịch trực ----------
function viewLich() {
  const weeks = S.data.weeks;
  if (!weeks.length) {
    return `<h2>Lịch trực</h2><div class="panel">Chưa có tuần nào.
      <button class="primary" data-act="gen">${batchLabel()}</button></div>`;
  }
  if (!weeks.some((w) => w.monday === ui.monday)) ui.monday = weeks[weeks.length - 1].monday;
  const i = weeks.findIndex((w) => w.monday === ui.monday);
  const lastWeek = weeks[weeks.length - 1];
  const w = weeks[i];
  const isLast = i === weeks.length - 1;
  const changes = S.data.changes.filter((c) => c.cells.some((x) => x.monday === w.monday));
  const changedNote = (cell) => changes.filter((c) => c.cells.some((x) => sameCell(x, cell))).map((c) => c.desc + (c.note ? " — " + c.note : "")).join("\n");

  const chip = (cell) => {
    const note = changedNote(cell);
    const cls = ["chip", sameCell(ui.pick, cell) && "picked", note && "changed"].filter(Boolean).join(" ");
    return `<button class="${cls}" data-act="pick" data-cell='${esc(JSON.stringify(cell))}' title="${esc(note || "Bấm để xem vì sao và đổi ca")}">${esc(cellName(cell))}</button>`;
  };
  const days = [0, 1, 2, 3, 4, 5, 6];
  const rest = (d) => (isRest(w.monday, d) ? ' class="rest"' : "");

  return `
    <div class="row head">
      <button data-act="prev" ${i === 0 ? "disabled" : ""} aria-label="Tuần trước">◀</button>
      <h2>Tuần ${dm(w.monday)} – ${dmy(addDays(w.monday, 6))}</h2>
      <button data-act="next" ${isLast ? "disabled" : ""} aria-label="Tuần sau">▶</button>
      <select data-change="week" aria-label="Chọn tuần">${weeks.map((x) => `<option value="${x.monday}" ${x.monday === w.monday ? "selected" : ""}>${dmy(x.monday)}</option>`).join("")}</select>
      ${w.legacy ? '<span class="badge legacy">Kế thừa từ lịch cũ</span>' : '<span class="badge">Xếp bằng thuật toán</span>'}
      <span class="spacer"></span>
      <button class="primary big" data-act="wiz-open">⇄ Đổi ca trực</button>
    </div>

    ${viewDebts()}

    <div class="panel">
      <table class="week">
        <tr>${days.map((d) => `<th${rest(d)}>${DAY_NAMES[d]}<small>${dm(addDays(w.monday, d))}</small></th>`).join("")}<th>Ghi chú</th></tr>
        <tr>${days.map((d) => `<td${rest(d)}>${chip({ monday: w.monday, day: d, role: "main", idx: 0 })}</td>`).join("")}<td class="label">Lịch phòng</td></tr>
        <tr>${days.map((d) => `<td${rest(d)}>${w.sub[d].slice(0, subBase(addDays(w.monday, d))).map((_, k) => chip({ monday: w.monday, day: d, role: "sub", idx: k })).join("")}</td>`).join("")}<td class="label">Phụ</td></tr>
        ${days.some((d) => w.sub[d].length > subBase(addDays(w.monday, d))) ? `<tr>${days.map((d) => `<td${rest(d)}>${w.sub[d].slice(subBase(addDays(w.monday, d))).map((_, k) => chip({ monday: w.monday, day: d, role: "sub", idx: k + subBase(addDays(w.monday, d)) })).join("")}</td>`).join("")}<td class="label">Tăng cường</td></tr>` : ""}
      </table>
      ${offMain(w)}
      <p class="muted tip">Bấm vào tên một người để xem vì sao họ được xếp ca đó và để đổi ca.</p>
    </div>

    ${viewPick()}

    <div class="cols">
      <div>${viewCalendar(w.monday)}</div>
      <div>
        <div class="panel">
          <h3>Xếp tiếp lịch mới</h3>
          <p class="muted" style="margin:0 0 8px">Lịch đã xếp đến hết <b>${dmy(addDays(lastWeek.monday, 6))}</b>. Nút dưới đây xếp đợt kế tiếp, không liên quan đến tuần đang xem.</p>
          <div class="stack">
            <button class="primary" data-act="gen">${batchLabel()}</button>
            <button class="danger" data-act="del" ${lastWeek.legacy ? "disabled" : ""} title="Xoá đợt cuối cùng do ứng dụng xếp">Xoá đợt cuối: ${periodLabel(lastWeek.monday)}</button>
          </div>
          <h3 style="margin-top:18px">Tuần đang xem: ${dm(w.monday)} – ${dm(addDays(w.monday, 6))}</h3>
          <div class="stack">
            <button data-act="regen" ${w.legacy ? "disabled" : ""} title="Giữ nguyên các tuần trước, xếp lại tuần này và các tuần sau (dùng khi có người nghỉ, chuyển đi, về thêm)">Xếp lại từ tuần này trở đi</button>
            <button data-act="xls-week">Xuất Excel tuần này</button>
          </div>
          <h3 style="margin-top:18px">Tất cả</h3>
          <div class="stack">
            <button data-act="xls-all">Xuất Excel tất cả các tuần</button>
          </div>
        </div>
        <details class="panel fold" data-fold="changes" ${ui.open.changes ? "open" : ""}>
          <summary>Thay đổi trong tuần <span class="badge">${changes.length}</span></summary>
          ${changes.length ? `<ul class="notes">${changes.map((c) => `<li>${esc(c.desc)}${c.note ? ` — <em>${esc(c.note)}</em>` : ""} <small>(${esc(c.at)})</small></li>`).join("")}</ul>` : '<span class="muted">Chưa có đổi ca nào.</span>'}
        </details>
        <details class="panel fold" data-fold="note" ${ui.open.note ? "open" : ""}>
          <summary>Ghi chú của tuần ${w.note ? '<span class="badge">có ghi chú</span>' : ""}</summary>
          <textarea id="week-note" rows="3" placeholder="Ví dụ: tuần có đoàn kiểm tra, tăng cường trực…">${esc(w.note)}</textarea>
          <div class="row end" style="margin-top:8px"><button data-act="save-note">Lưu ghi chú</button></div>
        </details>
      </div>
    </div>`;
}

// Số người trực phụ theo quy định của một ngày (giai đoạn khai sau cùng được ưu tiên).
function subBase(date) {
  const p = [...S.data.sub_periods].reverse().find((x) => x.from <= date && (!x.to || date <= x.to));
  return p ? Math.min(2, Math.max(1, p.count)) : 2;
}

const ABSENCE_KINDS = { leave: "Nghỉ phép", mission: "Công tác", study: "Đi học" };

// Ngoài thời gian tham gia trực: chưa đến ngày bắt đầu hoặc đã qua ngày kết thúc.
function outOfService(svc, date) {
  return !!svc && ((!!svc.start && date < svc.start) || (!!svc.end && date > svc.end));
}
function awayOn(name, date) {
  return outOfService(S.data.service[name], date) || S.data.absences.some((a) => a.name === name && a.from <= date && date <= a.to);
}
// Lý do một người vắng ngày `date`, để hiện cạnh tên.
function awayReason(name, date) {
  const svc = S.data.service[name];
  if (svc && svc.start && date < svc.start) return `bắt đầu trực từ ${dmy(svc.start)}`;
  if (svc && svc.end && date > svc.end) return `kết thúc từ ${dmy(addDays(svc.end, 1))}`;
  const a = S.data.absences.find((x) => x.name === name && x.from <= date && date <= x.to);
  return a ? `${(a.note || ABSENCE_KINDS[a.kind || "leave"]).toLowerCase()}, đến ${dmy(a.to)}` : "";
}

// Ai nghỉ trực chính theo lượt, ai vắng cả tuần.
function offMain(w) {
  if (w.legacy) return "";
  const days = [0, 1, 2, 3, 4, 5, 6].map((d) => addDays(w.monday, d));
  const gone = S.data.ring.filter((p) => days.every((d) => awayOn(p, d)));
  const off = S.data.ring.filter((p) => !w.main.includes(p) && !gone.includes(p));
  const lines = [];
  // Có mặt cả Thứ 6, Thứ 7, Chủ nhật mà không có ca nào trong ba ngày đó.
  const late = days.slice(4);
  const busy = [4, 5, 6].flatMap((d) => [w.main[d], ...w.sub[d]]);
  const free = [...S.data.ring, ...S.data.sub_only].filter((p) => !busy.includes(p) && late.every((d) => !awayOn(p, d)));
  const why = S.data.holidays.includes(days[4])
    ? "— Thứ 6 tuần này là ngày lễ, cả ba ngày đều là ngày nghỉ nên mỗi người chỉ trực một ca, không gộp được."
    : "— tuần này số ca ba ngày cuối tuần nhiều hơn số người có thể gộp ca.";
  lines.push(`<p class="tip"><b>Nghỉ trọn Thứ 6 – Chủ nhật tuần này:</b> ${free.length ? `${esc(free.join(", "))} <span class="muted">— không có ca nào trong ba ngày này.</span>` : `không có ai <span class="muted">${why}</span>`}</p>`);
  if (off.length) lines.push(`<p class="tip"><b>Nghỉ trực chính tuần này:</b> ${esc(off.join(", "))} <span class="muted">— đến lượt nghỉ theo vòng xoay; ca chính vẫn tính điểm nên những người này được bù bằng ca phụ.</span></p>`);
  if (gone.length) lines.push(`<p class="tip"><b>Vắng cả tuần:</b> ${gone.map((p) => `${esc(p)} <span class="muted">(${esc(awayReason(p, w.monday))})</span>`).join(", ")}</p>`);
  return lines.join("");
}

// Tổng quan ba tháng dương lịch quanh tuần đang xem: tháng trước, tháng này, tháng sau.
// Bảng lịch của một tháng dương lịch. `monday` là tuần đang xem (để tô nổi); bỏ trống khi
// dựng bản in: không tô tuần, không gắn thao tác bấm.
function monthTable(ym, monday) {
  const byDate = {};
  for (const w of S.data.weeks) for (let d = 0; d < 7; d++) byDate[addDays(w.monday, d)] = { w, d };
  const cell = (date, d) => {
    if (date.slice(0, 7) !== ym) return '<td class="out"></td>';
    const e = byDate[date];
    const cls = [d >= 5 || S.data.holidays.includes(date) ? "rest" : "", monday && e && e.w.monday === monday ? "cur" : "", monday && e ? "has" : ""].join(" ");
    const body = e
      ? `<b>${esc(e.w.main[e.d])}</b><small>${esc(e.w.sub[e.d].join(", "))}</small>`
      : '<small class="muted">chưa xếp</small>';
    const attrs = monday && e ? `data-act="goto" data-monday="${e.w.monday}" title="Xem tuần ${dm(e.w.monday)}"` : "";
    return `<td class="${cls}" ${attrs}><span class="dnum">${+date.slice(8)}</span>${body}</td>`;
  };
  const first = ym + "-01";
  const start = addDays(first, -((new Date(first + "T00:00:00Z").getUTCDay() + 6) % 7));
  const rows = [];
  for (let i = 0; addDays(start, i).slice(0, 7) <= ym; i += 7) {
    rows.push(`<tr>${[0, 1, 2, 3, 4, 5, 6].map((d) => cell(addDays(start, i + d), d)).join("")}</tr>`);
  }
  return `<table class="cal"><tr>${DAY_NAMES.map((n, d) => `<th${d >= 5 ? ' class="rest"' : ""}>${n}</th>`).join("")}</tr>${rows.join("")}</table>`;
}
const monthName = (ym) => `${ym.slice(5)}/${ym.slice(0, 4)}`;

// Dựng trang in lịch một tháng rồi mở hộp thoại in của hệ điều hành.
async function printMonth(ym) {
  const days = S.data.holidays.filter((h) => h.slice(0, 7) === ym);
  const names = [...new Set(days.map((h) => S.data.holiday_names[h]).filter(Boolean))];
  $("#print-area").innerHTML = `
    <h1>LỊCH TRỰC THÁNG ${monthName(ym)}</h1>
    ${monthTable(ym, null)}
    <p>Tên in đậm: trực chính (lịch phòng). Dòng dưới: trực phụ${S.data.boosts.length ? " và tăng cường" : ""}. Ô tô màu: Thứ 7, Chủ nhật, ngày lễ${names.length ? ` (${esc(names.join(", "))})` : ""}.</p>`;
  try {
    await invoke("print_page");
  } catch (e) {
    toast(String(e), true);
  }
}

function viewCalendar(monday) {
  const [y, m] = monday.split("-").map(Number);
  const months = [-1, 0, 1].map((k) => new Date(Date.UTC(y, m - 1 + k, 1)).toISOString().slice(0, 7));
  const grid = (ym) => `<div class="row between cal-head"><h4>Tháng ${monthName(ym)}</h4><button data-act="print-month" data-ym="${ym}">In tháng ${monthName(ym)}</button></div>
      ${monthTable(ym, monday)}`;
  return `
    <div class="panel">
      <div class="row">
        <h3 style="margin:0">Tổng quan 3 tháng</h3>
        <span class="muted">Tên đậm là lịch phòng, dòng dưới là trực phụ. Bấm vào một ngày để xem tuần đó.</span>
        <span class="spacer"></span>
        <span class="key rest">Ngày nghỉ</span><span class="key cur">Tuần đang xem</span>
      </div>
      ${months.map(grid).join("")}
    </div>`;
}

// Ô đang chọn: lời giải thích và lối vào đổi ca.
function viewPick() {
  if (!ui.pick) return "";
  const name = cellName(ui.pick);
  const why = ui.explain
    ? `<ul class="notes why">${ui.explain.lines.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>`
    : '<p class="muted">Đang lấy lời giải thích…</p>';
  return `
    <div class="panel swap">
      <div class="row">
        <h3 style="margin:0">Vì sao ${esc(name)} trực ${esc(shiftText(ui.pick))}?</h3>
        <span class="spacer"></span>
        <button class="primary" data-act="wiz-open" data-preset="1">⇄ Đổi ca này</button>
        <button data-act="pick-close">Đóng</button>
      </div>
      ${why}
    </div>`;
}

// ---------- Đổi ca: nhắc trực trả và trình hướng dẫn từng bước ----------
const todayIso = () => { const d = new Date(); return new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate())).toISOString().slice(0, 10); };
const dateOf = (c) => addDays(c.monday, c.day);
const kindOf = (date) => (S.data.holidays.includes(date) ? "lễ" : (new Date(date + "T00:00:00Z").getUTCDay() + 6) % 7 >= 5 ? "cuối tuần" : "ngày thường");
const shiftText = (c) => `${DAY_NAMES[c.day]} ${dm(dateOf(c))} (${c.role === "main" ? "lịch phòng" : "phụ"}, ${kindOf(dateOf(c))})`;
const openDebts = () => S.data.debts.filter((d) => !d.paid);

// Các ca của một người kể từ ngày `from`, sớm nhất trước.
function shiftsOf(name, from) {
  const out = [];
  for (const w of S.data.weeks) {
    for (let day = 0; day < 7; day++) {
      if (addDays(w.monday, day) < from) continue;
      if (w.main[day] === name) out.push({ monday: w.monday, day, role: "main", idx: 0 });
      w.sub[day].forEach((p, idx) => { if (p === name) out.push({ monday: w.monday, day, role: "sub", idx }); });
    }
  }
  return out;
}
// Người này có trực được ngày đó không: chưa có ca trong ngày và không vắng.
// Sau khi `name` nhận ca `cell`, ngày đó vẫn phải có ít nhất một người tự chủ tốt.
function mixOk(cell, name) {
  const weak = S.data.needs_support;
  if (!people().some((p) => !weak.includes(p))) return true;
  const w = S.data.weeks.find((x) => x.monday === cell.monday);
  const crew = [w.main[cell.day], ...w.sub[cell.day]];
  crew[cell.role === "main" ? 0 : cell.idx + 1] = name;
  return crew.some((p) => !weak.includes(p));
}

function freeOn(name, date) {
  const busy = S.data.weeks.some((w) => [0, 1, 2, 3, 4, 5, 6].some((d) => addDays(w.monday, d) === date && [w.main[d], ...w.sub[d]].includes(name)));
  const away = awayOn(name, date);
  return !busy && !away;
}

function viewDebts() {
  const debts = openDebts();
  if (!debts.length) return "";
  return `
    <div class="panel remind">
      <h3>Cần trực trả (${debts.length})</h3>
      ${debts.map((d) => `
        <div class="row debt">
          <span><b>${esc(d.debtor)}</b> cần trực trả cho <b>${esc(d.creditor)}</b> — ${esc(d.creditor)} đã trực thay ca ${esc(shiftText(d.cell))}.</span>
          <span class="spacer"></span>
          <button class="primary" data-act="debt-pay" data-id="${d.id}">Chọn ca trực trả</button>
          <button data-act="debt-skip" data-id="${d.id}">Hai người đã tự thu xếp</button>
        </div>`).join("")}
    </div>`;
}

function viewWizard() {
  const z = ui.wiz;
  if (!z) return "";
  const from = todayIso();
  const pill = (act, value, label, extra = "") => `<button class="opt" data-act="${act}" data-v='${esc(JSON.stringify(value))}'>${label}${extra}</button>`;
  const shiftList = (cells, act, mark) => cells.length
    ? `<div class="opts">${cells.map((c) => pill(act, c, esc(shiftText(c)), mark && mark(c) ? ' <span class="badge ok">nên chọn</span>' : "")).join("")}</div>`
    : '<p class="muted">Không có ca nào phù hợp trong lịch đã xếp.</p>';
  let title, body, step;

  if (z.step === "who") {
    [step, title] = [1, "Ai muốn đổi ca?"];
    body = `<div class="opts grid">${people().map((p) => pill("wiz-who", p, esc(p))).join("")}</div>`;
  } else if (z.step === "shift") {
    [step, title] = [2, `${z.who} muốn đổi ca nào?`];
    body = `<p class="muted">Các ca của ${esc(z.who)} từ hôm nay trở đi.</p>${shiftList(shiftsOf(z.who, from), "wiz-shift")}`;
  } else if (z.step === "partner") {
    [step, title] = [3, `${z.who} đổi với ai?`];
    body = `<p class="muted">Ca cần đổi: ${esc(shiftText(z.cell))}.</p>
      <div class="opts grid">${people().filter((p) => p !== z.who && !(awayOn(p, dateOf(z.cell)) && !shiftsOf(p, todayIso()).length)).map((p) => pill("wiz-partner", p, esc(p))).join("")}</div>`;
  } else if (z.step === "how") {
    [step, title] = [4, `${z.who} và ${z.partner} đổi thế nào?`];
    const date = dateOf(z.cell);
    // Đổi qua lại hợp lệ khi không ai bị hai ca trong một ngày.
    const swaps = shiftsOf(z.partner, from).filter((c) => dateOf(c) === date || (freeOn(z.who, dateOf(c)) && freeOn(z.partner, date) && mixOk(c, z.who) && mixOk(z.cell, z.partner)));
    const canCover = freeOn(z.partner, date) && mixOk(z.cell, z.partner);
    body = `
      <h4>Cách 1: Hai người đổi ca cho nhau</h4>
      <p class="muted">${esc(z.partner)} trực ca ${esc(shiftText(z.cell))} của ${esc(z.who)}. Chọn ca của ${esc(z.partner)} mà ${esc(z.who)} sẽ trực thay vào:</p>
      ${shiftList(swaps, "wiz-other", (c) => kindOf(dateOf(c)) === kindOf(date))}
      <h4>Cách 2: ${esc(z.partner)} trực thay, chưa đổi ca nào</h4>
      ${canCover ? `<div class="opts">
          <button class="opt ${z.owe === true ? "on" : ""}" data-act="wiz-owe" data-v="true" aria-pressed="${z.owe === true}">${esc(z.who)} sẽ trực trả sau <small>— ứng dụng ghi lại và nhắc</small></button>
          <button class="opt ${z.owe === false ? "on" : ""}" data-act="wiz-owe" data-v="false" aria-pressed="${z.owe === false}">Không cần trực trả</button>
        </div>
        <div class="row end" style="margin-top:12px">
          <button class="primary big" data-act="wiz-cover" ${typeof z.owe === "boolean" ? "" : "disabled"}>Xác nhận: ${esc(z.partner)} trực thay</button>
        </div>` : `<p class="muted">${esc(z.partner)} đã có ca hoặc đang vắng ngày ${dm(date)} nên không trực thay được.</p>`}`;
  } else if (z.step === "payback") {
    const d = S.data.debts.find((x) => x.id === z.debt);
    [step, title] = [1, `${d.debtor} trực trả cho ${d.creditor}`];
    const kind = kindOf(dateOf(d.cell));
    // Không tính chính ca đã được trực thay: nhận lại ca đó là huỷ việc trực thay, không phải trả.
    const cells = shiftsOf(d.creditor, from).filter((c) => !sameCell(c, d.cell) && freeOn(d.debtor, dateOf(c)) && mixOk(c, d.debtor));
    body = `<p class="muted">${esc(d.creditor)} đã trực thay ca ${esc(shiftText(d.cell))}. Chọn một ca của ${esc(d.creditor)} để ${esc(d.debtor)} trực thay lại. Nên chọn ca cùng loại (${kind}) cho công bằng.</p>
      ${shiftList(cells, "wiz-pay", (c) => kindOf(dateOf(c)) === kind)}`;
  } else {
    [step, title] = [z.debt ? 2 : 5, "Kiểm tra lại rồi bấm Đồng ý"];
    const lines = z.debt
      ? [`${z.who} sẽ trực ca ${shiftText(z.cell)} thay cho ${z.partner}.`, "Khoản trực trả này được chốt, ứng dụng thôi nhắc."]
      : z.other
        ? [`${z.partner} sẽ trực ca ${shiftText(z.cell)}.`, `${z.who} sẽ trực ca ${shiftText(z.other)}.`]
        : [`${z.partner} sẽ trực ca ${shiftText(z.cell)} thay cho ${z.who}.`, z.owe ? `Ứng dụng sẽ nhắc ${z.who} trực trả cho ${z.partner}.` : "Không cần trực trả."];
    body = `<ul class="notes sum">${lines.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>
      <label class="field">Lý do (không bắt buộc)
        <input id="wiz-note" placeholder="Ví dụ: đi công tác, việc gia đình…" value="${esc(z.note || "")}">
      </label>
      <div class="row end" style="margin-top:16px"><button class="primary big" data-act="wiz-ok">Đồng ý</button></div>`;
  }
  const total = z.debt ? 2 : 5;
  return `
    <div class="overlay">
      <div class="wizard" role="dialog" aria-label="Đổi ca trực">
        <div class="row">
          <span class="badge">Bước ${step}/${total}</span>
          <span class="spacer"></span>
          <button data-act="wiz-close" aria-label="Đóng">✕</button>
        </div>
        <h2>${esc(title)}</h2>
        ${body}
        ${z.history.length ? '<div class="row" style="margin-top:16px"><button data-act="wiz-back">← Quay lại</button></div>' : ""}
      </div>
    </div>`;
}

// Sang bước kế tiếp, nhớ bước cũ để "Quay lại".
function wizGo(step, patch) {
  const { history, ...now } = ui.wiz;
  ui.wiz = { ...now, ...patch, step, history: [...history, now] };
  render();
}

// ---------- Cán bộ ----------
function everScheduled(name) {
  return S.data.weeks.some((w) => w.main.includes(name) || w.sub.some((day) => day.includes(name)));
}
// Trạng thái hiện tại của một cán bộ trong danh sách.
function staffState(p) {
  const today = todayIso();
  if (p.end && today > p.end) return `Đã kết thúc từ ${dmy(addDays(p.end, 1))}`;
  if (p.start && today < p.start) return `Bắt đầu trực từ ${dmy(p.start)}`;
  const a = S.data.absences.filter((x) => x.name === p.name && x.to >= today).sort((x, y) => x.from.localeCompare(y.from))[0];
  if (a) return `${a.note || ABSENCE_KINDS[a.kind || "leave"]}: ${dmy(a.from)} – ${dmy(a.to)}`;
  return p.end ? `Đang trực, kết thúc sau ngày ${dmy(p.end)}` : "Đang trực";
}

function staffDraft() {
  if (!ui.staff) {
    ui.staff = [...S.data.ring, ...S.data.sub_only].map((name) => ({ name, weak: S.data.needs_support.includes(name), start: S.data.service[name]?.start || "", end: S.data.service[name]?.end || "", relief: S.data.relief[name] || 0 }));
  }
  return ui.staff;
}

function viewCanBo() {
  const staff = staffDraft();
  return `
    <h2>Cán bộ &amp; nghỉ phép</h2>
    <p class="hint">Thứ tự trong bảng là thứ tự xoay vòng trực chính. Sửa xong bấm “Lưu danh sách”; mục Hỗ trợ giải thích từng cột.</p>
    <div class="panel">
      <div class="row between">
        <h3>Danh sách cán bộ (${staff.length}) <span class="muted" style="font-weight:400">— ${staff.filter((p) => !outOfService(p, todayIso())).length} người đang trong biên chế trực</span></h3>
        <div class="row"><input id="new-name" placeholder="Tên cán bộ mới"><button data-act="add">Thêm</button></div>
      </div>
      <table class="list staff">
        <tr><th class="num">#</th><th>Cán bộ</th><th>Trạng thái</th><th>Năng lực</th><th>Giảm định mức</th><th>Thứ tự xoay vòng</th><th></th></tr>
        ${staff.map((p, i) => {
          const off = outOfService(p, todayIso());
          const state = staffState(p);
          const open = ui.staffOpen === p.name;
          return `<tr class="${off ? "off" : ""}">
            <td class="num">${i + 1}</td>
            <td><b>${esc(p.name)}</b></td>
            <td><span class="st ${off ? "st-off" : state.startsWith("Đang trực") ? "st-ok" : "st-away"}">${esc(state)}</span></td>
            <td><select data-change="rank" data-i="${i}" aria-label="Năng lực của ${esc(p.name)}"><option value="strong">Tự chủ tốt</option><option value="weak" ${p.weak ? "selected" : ""}>Cần hỗ trợ</option></select></td>
            <td><input type="number" min="0" max="50" step="5" style="width:62px" data-change="relief" data-i="${i}" value="${p.relief}" aria-label="Giảm định mức của ${esc(p.name)}"> %${p.relief > 0 && p.relief === (S.data.relief[p.name] || 0) && reliefFrom(p.name) ? `<div class="muted" style="font-size:12px">từ tuần ${dmy(reliefFrom(p.name))}</div>` : ""}</td>
            <td><button data-act="up" data-i="${i}" ${i === 0 ? "disabled" : ""} aria-label="Lên">↑</button> <button data-act="down" data-i="${i}" ${i === staff.length - 1 ? "disabled" : ""} aria-label="Xuống">↓</button></td>
            <td class="num"><button data-act="staff-more" data-name="${esc(p.name)}">${open ? "Đóng" : "Bắt đầu / kết thúc…"}</button></td>
          </tr>${open ? `<tr class="detail"><td></td><td colspan="6">
            <div class="row">
              <label>Bắt đầu trực từ ngày <input type="date" data-change="svc-start" data-i="${i}" value="${p.start}"></label>
              <label>Kết thúc sau ngày <input type="date" data-change="svc-end" data-i="${i}" value="${p.end}"></label>
              ${everScheduled(p.name) ? "" : `<button class="danger" data-act="rm" data-i="${i}">Xoá hẳn (chưa từng được xếp lịch)</button>`}
            </div>
            <p class="muted" style="margin:6px 0 0">Để trống cả hai nếu đang trực bình thường. Người chuyển đi: ghi ngày kết thúc, tên sẽ mờ đi nhưng lịch sử vẫn còn. Người sắp về: ghi ngày bắt đầu.</p>
          </td></tr>` : ""}`;
        }).join("")}
      </table>
      <details style="margin-top:12px">
        <summary>Nhập nhanh cả danh sách</summary>
        <p class="muted">Mỗi dòng một tên, theo thứ tự xoay vòng.</p>
        <textarea id="bulk" rows="8">${esc(staff.map((p) => p.name).join("\n"))}</textarea>
        <div class="row end" style="margin-top:8px"><button data-act="bulk">Dùng danh sách này</button></div>
      </details>
      <div class="row between" style="margin-top:14px">
        <label class="field" style="margin:0">Áp dụng từ tuần
          <select id="staff-from">
            <option value="">${dmy(S.next_monday)} — tuần chưa xếp đầu tiên</option>
            ${S.data.weeks.filter((w) => !w.legacy).reverse().map((w) => `<option value="${w.monday}">${dmy(w.monday)} — xếp lại từ tuần này trở đi</option>`).join("")}
          </select>
        </label>
        <div class="row">
          <button data-act="staff-reset">Hoàn tác</button>
          <button class="primary" data-act="staff-save">Lưu danh sách</button>
        </div>
      </div>
    </div>
    <div class="grid2">
      <div class="panel">
        <h3>Vắng mặt: nghỉ phép, công tác, đi học</h3>
        <p class="muted">Người vắng không bị xếp trực trong những ngày này. Vắng ngắn thì ca chính của họ có người trực thay; vắng dài ngày thì rời vòng trực chính, những người phía sau dồn lên. <b>Nghỉ phép</b>: về sẽ được xếp bù dần. <b>Công tác do chỉ huy điều động</b> và <b>đi học</b>: được tính công như người ở nhà, không phải trực bù, và được ghi vào sổ phụ.</p>
        <div class="row">
          <select id="ab-name">${people().map((p) => `<option>${esc(p)}</option>`).join("")}</select>
          <input type="date" id="ab-from" value="${S.next_monday}" aria-label="Từ ngày">
          <input type="date" id="ab-to" value="${S.next_monday}" aria-label="Đến ngày">
        </div>
        <div class="row" style="margin-top:8px">
          <select id="ab-kind" aria-label="Loại vắng mặt"><option value="leave">Nghỉ phép, việc riêng</option><option value="mission">Công tác do chỉ huy điều động</option><option value="study">Đi học, biệt phái dài ngày</option></select>
          <input id="ab-note" placeholder="Lý do" style="flex:1">
          <button data-act="ab-add">Thêm</button>
        </div>
        <table class="list" style="margin-top:12px">
          <tr><th>Cán bộ</th><th>Loại</th><th>Từ</th><th>Đến</th><th>Lý do</th><th></th></tr>
          ${S.data.absences.map((a, i) => `<tr><td>${esc(a.name)}</td><td>${ABSENCE_KINDS[a.kind || "leave"]}</td><td>${dmy(a.from)}</td><td>${dmy(a.to)}</td><td>${esc(a.note)}</td><td><button class="danger" data-act="ab-rm" data-i="${i}">Xoá</button></td></tr>`).join("") || '<tr><td colspan="5" class="muted">Chưa có ai nghỉ.</td></tr>'}
        </table>
      </div>
      <div class="panel">
        <h3>Trực tăng cường</h3>
        <p class="muted">Trong đợt tăng cường, mỗi ngày có nhiều người trực hơn mức thường lệ (1 chính và số trực phụ đang quy định). Khai theo tỷ lệ quân số có mặt (ví dụ 50%) hoặc theo số người mỗi ngày (ví dụ 5 đồng chí). Tuần nào đã xếp thì mở tuần đó và bấm “Xếp lại từ tuần này”.</p>
        <div class="row">
          <input type="date" id="boost-from" value="${S.next_monday}" aria-label="Từ ngày">
          <input type="date" id="boost-to" value="${addDays(S.next_monday, 6)}" aria-label="Đến ngày">
          <select id="boost-mode" aria-label="Cách tính"><option value="percent">Tỷ lệ % quân số có mặt</option><option value="count">Số người trực mỗi ngày</option></select>
          <input type="number" id="boost-value" value="50" min="1" max="100" style="width:80px" aria-label="Giá trị">
        </div>
        <div class="row" style="margin-top:8px">
          <input id="boost-note" placeholder="Lý do, ví dụ: bảo vệ dịp lễ" style="flex:1">
          <button data-act="boost-add">Thêm</button>
        </div>
        <table class="list" style="margin-top:12px">
          <tr><th>Từ</th><th>Đến</th><th>Mức</th><th>Lý do</th><th></th></tr>
          ${S.data.boosts.map((b, i) => `<tr><td>${dmy(b.from)}</td><td>${dmy(b.to)}</td><td>${b.count ? `${b.count} người mỗi ngày` : `${vn(b.percent)}% quân số có mặt`}</td><td>${esc(b.note)}</td><td><button class="danger" data-act="boost-rm" data-i="${i}">Xoá</button></td></tr>`).join("") || '<tr><td colspan="5" class="muted">Chưa có đợt trực tăng cường nào.</td></tr>'}
        </table>
      </div>
    </div>`;
}

// ---------- Thống kê ----------
function tallyCells(t) {
  return `<td>${esc(t.name)}</td><td class="num">${t.main}</td><td class="num">${t.sub}</td><td class="num">${t.main + t.sub}</td><td class="num">${t.weekend}</td><td class="num">${t.holiday}</td><td class="num">${vn(t.points)}</td><td class="num">${t.free_weekends}</td>`;
}
const TALLY_HEADS = '<th>Cán bộ</th><th class="num">Ca chính</th><th class="num">Ca phụ</th><th class="num">Tổng ca</th><th class="num">Ca cuối tuần</th><th class="num">Ca ngày lễ</th><th class="num">Điểm</th><th class="num" title="Số tuần có mặt mà không có ca nào từ Thứ 6 đến Chủ nhật">Nghỉ trọn T6–CN</th>';

// Điểm của một ca theo loại ngày.
const weightOf = (date) => ({ "lễ": S.data.holiday_weight, "cuối tuần": S.data.weekend_weight, "ngày thường": 1 })[kindOf(date)];

// Người đến lượt trực chính theo vòng xoay ở một ô; null với lịch cũ hoặc tuần trước mốc vòng hiện tại.
function ringTurn(w, d) {
  const { ring, anchor, main_order } = S.data;
  if (w.turn && w.turn.length === 7) return w.legacy ? null : w.turn[d];
  if (w.legacy || !anchor || w.monday < anchor || !ring.length) return null;
  const order = main_order === "spread" ? [5, 0, 1, 2, 6, 3, 4] : [0, 1, 2, 3, 4, 5, 6];
  const week = Math.round((new Date(w.monday + "T00:00:00Z") - new Date(anchor + "T00:00:00Z")) / 604800000);
  const n = ring.length;
  return ring[(((week - order.indexOf(d)) % n) + n) % n];
}

// Mọi ca của một người trong khoảng ngày [from, to], sớm nhất trước.
function shiftsBetween(name, from, to) {
  const out = [];
  for (const w of S.data.weeks) {
    for (let d = 0; d < 7; d++) {
      const date = addDays(w.monday, d);
      if (date < from || date > to) continue;
      if (w.main[d] === name) {
        const turn = ringTurn(w, d);
        out.push({ date, day: d, role: "Trực chính", note: !turn ? "" : turn === name ? "đúng lượt xoay tua" : `thay lượt của ${turn}` });
      }
      w.sub[d].forEach((p, k) => { if (p === name) out.push({ date, day: d, role: k < subBase(date) ? "Trực phụ" : "Tăng cường" }); });
    }
  }
  return out;
}

// Bảng kê từng ca của một người trong một đợt: ngày nào, loại ngày, bao nhiêu điểm, tổng.
function pointsDetail(name, ym, cols) {
  const { from, to } = periodOf(ym);
  const shifts = shiftsBetween(name, from, to);
  const total = shifts.reduce((a, x) => a + weightOf(x.date), 0);
  const count = (kind) => shifts.filter((x) => kindOf(x.date) === kind);
  const part = (kind, label) => { const c = count(kind); return c.length ? `${c.length} ca ${label} × ${vn(weightOf(c[0].date))} = ${vn(c.length * weightOf(c[0].date))}` : ""; };
  const sum = [part("ngày thường", "ngày thường"), part("cuối tuần", "cuối tuần"), part("lễ", "ngày lễ")].filter(Boolean).join(" + ");
  return `<tr class="detail"><td colspan="${cols}">
    <b>${esc(name)}: từng ca từ ${dmy(from)} đến ${dmy(to)}</b>
    ${shifts.length ? `<table class="list mini">
      <tr><th>Ngày</th><th>Thứ</th><th>Ca</th><th>Loại ngày</th><th class="num">Điểm</th></tr>
      ${shifts.map((x) => `<tr><td>${dmy(x.date)}</td><td>${DAY_NAMES[x.day]}</td><td>${x.role}${x.note ? ` <span class="muted">(${esc(x.note)})</span>` : ""}</td><td>${kindOf(x.date)}${S.data.holiday_names[x.date] ? ` (${esc(S.data.holiday_names[x.date])})` : ""}</td><td class="num">${vn(weightOf(x.date))}</td></tr>`).join("")}
      <tr class="total"><td colspan="4">Tổng ${shifts.length} ca: ${sum}</td><td class="num">${vn(total)}</td></tr>
    </table>
    <p class="muted">Ca chính là ca xoay tua: ai cũng lần lượt trực, không do phần mềm chọn. Ca chính (đúng lượt hay trực thay người vắng) vẫn được tính điểm theo loại ngày như ca phụ; ai trực chính ít hơn thì được xếp trực phụ nhiều hơn để điểm cộng dồn ngang nhau.</p>` : '<p class="muted">Không có ca nào trong đợt này.</p>'}
  </td></tr>`;
}

// Điểm cộng dồn của một người, tách theo từng đợt.
function pointsByPeriod(s, cols) {
  const rows = [...S.monthly].reverse().map((m) => ({ m, r: m.rows.find((r) => r.name === s.name) })).filter((x) => x.r && x.r.main + x.r.sub > 0);
  return `<tr class="detail"><td colspan="${cols}">
    <b>${esc(s.name)}: điểm cộng dồn theo từng đợt</b>
    <table class="list mini">
      <tr><th>Đợt</th><th class="num">Ca chính</th><th class="num">Ca phụ</th><th class="num">Ca cuối tuần</th><th class="num">Ca ngày lễ</th><th class="num">Điểm</th></tr>
      ${rows.map(({ m, r }) => `<tr><td>${periodLabel(m.month)}</td><td class="num">${r.main}</td><td class="num">${r.sub}</td><td class="num">${r.weekend}</td><td class="num">${r.holiday}</td><td class="num">${vn(r.points)}</td></tr>`).join("")}
      <tr class="total"><td colspan="5">Tổng điểm đã trực</td><td class="num">${vn(s.points)}</td></tr>
    </table>
    <p class="muted">Trong đó ${vn(s.legacy_points)} điểm thuộc lịch cũ. “Số dư chia ca” ${vn(s.balance)} là con số phần mềm dùng để xếp: điểm trực từ khi dùng ứng dụng, cộng phần lệch của lịch cũ theo mức kế thừa, cộng phần ghi công khi đi học, công tác và phần điều chỉnh do giảm định mức. Muốn xem từng ca của một đợt, bấm vào tên ở bảng “Điểm theo đợt” phía trên.</p>
  </td></tr>`;
}

function viewThongKe() {
  const max = Math.max(1, ...S.stats.map((s) => s.balance));
  const legacyWeeks = S.data.weeks.filter((w) => w.legacy).length;
  if (!S.monthly.some((m) => m.month === ui.month)) ui.month = S.monthly.length ? S.monthly[0].month : null;
  const month = S.monthly.find((m) => m.month === ui.month);
  const monthMax = month ? Math.max(1, ...month.rows.map((r) => r.points)) : 1;
  return `
    <h2>Thống kê điểm trực</h2>
    <p class="hint">Ca ngày thường tính 1 điểm, ca Thứ 7, Chủ nhật tính ${vn(S.data.weekend_weight)} điểm, ca ngày lễ tính ${vn(S.data.holiday_weight)} điểm. Lịch được xếp mỗi lần một tháng, nhưng điểm đem ra so là điểm cộng dồn chứ không xoá về 0 mỗi tháng: tháng này ai ít hơn thì tháng sau được bù. Xem mục Hỗ trợ để hiểu rõ. Tháng gồm các tuần có ngày Thứ 2 nằm trong tháng.</p>
    <div class="panel">
      <div class="row" style="margin-bottom:10px">
        <h3 style="margin:0">Điểm theo đợt</h3>
        <select data-change="month" aria-label="Chọn đợt">${S.monthly.map((m) => `<option value="${m.month}" ${m.month === ui.month ? "selected" : ""}>Từ ${periodLabel(m.month)}</option>`).join("")}</select>
      </div>
      ${month ? `<p class="muted">Tính các ca từ <b>${dmy(periodOf(month.month).from)}</b> đến hết <b>${dmy(periodOf(month.month).to)}</b> (đợt xếp lịch ${monthLabel(month.month)}, gồm các tuần trọn vẹn từ Thứ 2 đến Chủ nhật).${periodSpill(month.month)} <b>Bấm vào một người</b> để xem từng ca và cách cộng điểm.</p>` : ""}
      <table class="list">
        <tr>${TALLY_HEADS}<th style="width:22%"></th></tr>
        ${month ? month.rows.map((r) => `<tr class="click ${ui.ptsOpen === r.name ? "open" : ""}" data-act="pts" data-name="${esc(r.name)}" title="Bấm để xem từng ca">${tallyCells(r)}<td><div class="bar" style="width:${(r.points / monthMax) * 100}%"></div></td></tr>${ui.ptsOpen === r.name ? pointsDetail(r.name, month.month, 9) : ""}`).join("") : '<tr><td colspan="9" class="muted">Chưa có dữ liệu.</td></tr>'}
      </table>
    </div>
    <div class="panel">
      <h3>Sổ phụ: trực tăng cường, công tác, đi học, giảm định mức</h3>
      <p class="muted">Ca trực tăng cường tính điểm như ca thường và đã nằm trong điểm chung. Ngày công tác do chỉ huy điều động và ngày đi học được ghi công: mỗi ngày bằng phần điểm của một người có mặt, nên khi về không phải trực bù. Chỉ tính trong các tuần đã xếp. Cột “Giảm định mức” là mức chỉ huy cho giảm vì làm việc nặng nhọc.</p>
      ${S.side.some((r) => r.boost_shifts || r.mission_days || r.study_days || r.relief) ? `<table class="list">
        <tr><th>Cán bộ</th><th class="num">Ca tăng cường</th><th class="num">Ngày công tác</th><th class="num">Ngày đi học</th><th class="num">Điểm ghi công</th><th class="num">Giảm định mức</th></tr>
        ${S.side.map((r) => `<tr><td>${esc(r.name)}</td><td class="num">${r.boost_shifts}</td><td class="num">${r.mission_days}</td><td class="num">${r.study_days}</td><td class="num"><b>${vn(r.credit)}</b></td><td class="num">${r.relief ? vn(r.relief) + "%" + (reliefFrom(r.name) ? ` <span class="muted">(từ ${dm(reliefFrom(r.name))})</span>` : "") : ""}</td></tr>`).join("")}
      </table>` : '<span class="muted">Chưa có ca tăng cường, ngày công tác hay ngày đi học nào trong các tuần đã xếp.</span>'}
    </div>
    <div class="panel">
      <h3>Sổ lễ dài</h3>
      <p class="muted">Số ca mỗi người đã trực trong từng dịp lễ. Lễ dài được chia đều riêng theo số ca: ai đã trực Tết nhiều thì Tết sau được xếp ít hơn. Lễ ngắn không chia riêng, chỉ tính ${vn(S.data.holiday_weight)} điểm vào điểm chung. Ca đổi tay được tính cho người thực sự trực.</p>
      ${S.holiday_ledger.occasions.length ? `<table class="list">
        <tr><th>Cán bộ</th>${S.holiday_ledger.occasions.map((o, i) => `<th class="num">${esc(o)}${S.holiday_ledger.long[i] ? " (dài)" : ""}</th>`).join("")}<th class="num">Tổng ca lễ dài</th></tr>
        ${S.holiday_ledger.rows.map((r) => `<tr><td>${esc(r.name)}</td>${r.counts.map((c) => `<td class="num">${c}</td>`).join("")}<td class="num"><b>${r.total_long}</b></td></tr>`).join("")}
      </table>` : '<span class="muted">Chưa khai ngày lễ nào.</span>'}
    </div>
    <div class="panel">
      <h3>Cộng dồn từ đầu</h3>
      <p class="muted">“Số dư chia ca” là phần lệch còn lại được chuyển sang tháng sau: ai số dư thấp sẽ được ưu tiên nhận ca cuối tuần, ngày lễ. Với ${legacyWeeks} tuần lịch cũ, chỉ ${S.data.inherit_pct}% độ lệch so với trung bình được mang sang.</p>
      <table class="list">
        <tr>${TALLY_HEADS}<th class="num">Trong đó lịch cũ</th><th class="num">Số dư chia ca</th><th style="width:16%"></th></tr>
        ${S.stats.map((s) => `<tr class="click ${ui.ptsAllOpen === s.name ? "open" : ""}" data-act="pts-all" data-name="${esc(s.name)}" title="Bấm để xem điểm theo từng đợt">${tallyCells(s)}<td class="num">${vn(s.legacy_points)}</td><td class="num">${vn(s.balance)}</td><td><div class="bar" style="width:${(s.balance / max) * 100}%"></div></td></tr>${ui.ptsAllOpen === s.name ? pointsByPeriod(s, 11) : ""}`).join("")}
      </table>
    </div>`;
}

// ---------- Nhật ký ----------
function viewNhatKy() {
  const rows = [...S.data.changes].reverse();
  return `
    <h2>Nhật ký đổi ca</h2>
    <p class="hint">Toàn bộ các lần đổi ca, thay người đã thực hiện trong ứng dụng.</p>
    <div class="panel">
      <table class="list">
        <tr><th style="width:150px">Thời điểm</th><th>Nội dung</th><th>Ghi chú</th></tr>
        ${rows.map((c) => `<tr><td>${esc(c.at)}</td><td>${esc(c.desc)}</td><td>${esc(c.note)}</td></tr>`).join("") || '<tr><td colspan="3" class="muted">Chưa có thay đổi nào.</td></tr>'}
      </table>
    </div>
    <div class="panel">
      <h3>Trực thay và trực trả</h3>
      <table class="list">
        <tr><th>Người được trực thay</th><th>Người trực thay</th><th>Ca</th><th>Tình trạng</th></tr>
        ${[...S.data.debts].reverse().map((d) => `<tr><td>${esc(d.debtor)}</td><td>${esc(d.creditor)}</td><td>${esc(shiftText(d.cell))}</td><td>${d.paid ? esc(d.paid) : '<span class="badge warn">Chưa trực trả</span>'}</td></tr>`).join("") || '<tr><td colspan="4" class="muted">Chưa có ca trực thay nào cần trả.</td></tr>'}
      </table>
    </div>`;
}

// ---------- Cài đặt ----------
// Gom các ngày lễ theo tên dịp, giữ thứ tự thời gian.
function holidayGroups(list) {
  const groups = [];
  for (const h of [...list].sort((a, b) => a.date.localeCompare(b.date))) {
    const g = groups.find((x) => x.name === h.name);
    if (g) g.dates.push(h.date);
    else groups.push({ name: h.name, long: h.long, dates: [h.date] });
  }
  return groups;
}

// Bản nháp các giai đoạn trực phụ: sửa xong phải bấm Lưu mới có hiệu lực.
function spDraft() {
  if (!ui.subPeriods) ui.subPeriods = S.data.sub_periods.map((x) => ({ ...x }));
  return ui.subPeriods;
}
function spDirty() {
  return JSON.stringify(spDraft()) !== JSON.stringify(S.data.sub_periods);
}

function viewCaiDat() {
  if (!ui.holidays) ui.holidays = S.data.holidays.map((date) => ({ date, name: S.data.holiday_names[date] || "Ngày lễ khác", long: S.data.holiday_long.includes(date) }));
  return `
    <h2>Cài đặt</h2>
    <div class="grid2">
      <div class="panel">
        <h3>Cách tính điểm</h3>
        <div class="row">
          <label class="field">Điểm ca Thứ 7, Chủ nhật
            <input type="number" id="set-weekend" min="1" max="5" step="0.5" value="${S.data.weekend_weight}" style="width:110px">
          </label>
          <label class="field">Điểm ca ngày lễ
            <input type="number" id="set-holiday" min="1" max="5" step="0.5" value="${S.data.holiday_weight}" style="width:110px">
          </label>
        </div>
        <p class="muted">Ca ngày thường tính 1 điểm. Ngày lễ rơi vào cuối tuần vẫn tính theo điểm ngày lễ.</p>
        <label class="field" style="margin-top:14px">Mức kế thừa chênh lệch từ lịch cũ: <b id="pct-label">${S.data.inherit_pct}%</b>
          <input type="range" id="set-pct" min="0" max="100" step="10" value="${S.data.inherit_pct}">
        </label>
        <p class="muted">0% = coi như mọi người bắt đầu ngang nhau; 100% = tính đủ chênh lệch của lịch cũ theo cách chấm điểm mới. Mức 50% bù dần phần lệch mà không dồn ca ngày nghỉ cho người trước đây trực ít.</p>
        <label class="field" style="margin-top:14px">Thứ tự xoay vòng trực chính
          <select id="set-order">
            <option value="classic" ${S.data.main_order === "classic" ? "selected" : ""}>Mỗi tuần lùi một ngày (như lịch cũ)</option>
            <option value="spread" ${S.data.main_order === "spread" ? "selected" : ""}>Giãn cuối tuần: Thứ 7 → Thứ 2 → Thứ 3 → Thứ 4 → CN → Thứ 5 → Thứ 6</option>
          </select>
        </label>
        <p class="muted">Kiểu lùi một ngày khiến ai trực chính Thứ 7 thì tuần sau trực chính Chủ nhật. Kiểu giãn cuối tuần để hai ca chính cuối tuần của một người cách nhau ít nhất 4 tuần. Thay đổi áp dụng cho các tuần chưa xếp.</p>
        <h3 style="margin-top:18px">Ngày lễ</h3>
        <p class="muted">Khai từng dịp lễ theo tên, khoảng ngày và loại. Ca ngày lễ tính ${vn(S.data.holiday_weight)} điểm. <b>Lễ ngắn</b> (một hai ngày) chỉ tính điểm như vậy. <b>Lễ dài</b> (như Tết) còn được chia đều riêng theo số ca, và vẫn cộng vào điểm chung.</p>
        <div class="row">
          <input id="hol-name" placeholder="Tên dịp lễ, ví dụ Tết Nguyên đán" style="flex:1;min-width:200px">
          <input type="date" id="hol-from" aria-label="Từ ngày">
          <input type="date" id="hol-to" aria-label="Đến ngày (để trống nếu chỉ một ngày)">
          <select id="hol-kind" aria-label="Loại lễ"><option value="short">Lễ ngắn</option><option value="long">Lễ dài (như Tết)</option></select>
          <button data-act="hol-add">Thêm</button>
        </div>
        <table class="list" style="margin-top:10px">
          ${holidayGroups(ui.holidays).map((g) => `<tr><td><b>${esc(g.name)}</b></td><td>${g.dates.length > 1 ? `${dmy(g.dates[0])} – ${dmy(g.dates[g.dates.length - 1])}` : dmy(g.dates[0])}</td><td class="num">${g.dates.length} ngày</td><td>${g.long ? "Lễ dài" : "Lễ ngắn"}</td><td><button class="danger" data-act="hol-rm" data-name="${esc(g.name)}">Xoá</button></td></tr>`).join("") || '<tr><td class="muted">Chưa khai ngày lễ nào.</td></tr>'}
        </table>
        <div class="row end" style="margin-top:16px"><button class="primary" data-act="set-save">Lưu cài đặt</button></div>
      </div>
      <div class="panel">
        <h3>Số người trực phụ theo giai đoạn ${spDirty() ? '<span class="st st-away">Có thay đổi chưa lưu</span>' : ""}</h3>
        <p class="muted">Bình thường mỗi ngày có 2 người trực phụ. Muốn đổi thì thêm một dòng với ngày bắt đầu và số người, rồi bấm <b>Lưu</b>. Ngày kết thúc có thể để trống: quy định áp dụng cho đến khi có dòng khác bắt đầu sau đó. Tuần nào đã xếp thì mở tuần đó và bấm “Xếp lại từ tuần này”.</p>
        <table class="list">
          <tr><th>Từ ngày</th><th>Đến ngày (có thể trống)</th><th>Trực phụ</th><th>Ghi chú</th><th></th></tr>
          ${spDraft().map((x, i) => `<tr>
            <td><input type="date" data-change="sp" data-f="from" data-i="${i}" value="${x.from}" aria-label="Từ ngày"></td>
            <td><input type="date" data-change="sp" data-f="to" data-i="${i}" value="${x.to}" aria-label="Đến ngày"></td>
            <td><select data-change="sp" data-f="count" data-i="${i}" aria-label="Số người trực phụ"><option value="1" ${x.count === 1 ? "selected" : ""}>1 người</option><option value="2" ${x.count === 2 ? "selected" : ""}>2 người</option></select></td>
            <td><input data-change="sp" data-f="note" data-i="${i}" value="${esc(x.note)}" placeholder="Ghi chú" style="width:100%"></td>
            <td class="num"><button class="danger" data-act="sp-rm" data-i="${i}">Xoá</button></td>
          </tr>`).join("") || '<tr><td colspan="5" class="muted">Chưa có dòng nào: ngày nào cũng 2 người trực phụ.</td></tr>'}
        </table>
        <div class="row between" style="margin-top:12px">
          <button data-act="sp-add">+ Thêm giai đoạn</button>
          <div class="row">
            <button data-act="sp-reset" ${spDirty() ? "" : "disabled"}>Hoàn tác</button>
            <button class="primary" data-act="sp-save" ${spDirty() ? "" : "disabled"}>Lưu</button>
          </div>
        </div>
      </div>
      <div class="panel">
        <h3>Sao lưu và khôi phục</h3>
        <p class="muted">Sao lưu ghi toàn bộ dữ liệu (lịch, cán bộ, vắng mặt, cài đặt, nhật ký đổi ca) ra một tệp. Nên sao lưu trước khi xếp lại lịch hoặc khi chuyển sang máy khác. Khôi phục sẽ <b>thay toàn bộ</b> dữ liệu hiện tại bằng dữ liệu trong tệp.</p>
        <div class="row">
          <button class="primary" data-act="backup">Sao lưu ra tệp…</button>
          <button data-act="restore">Khôi phục từ tệp…</button>
        </div>
      </div>
      <div class="panel">
        <h3>Kế thừa dữ liệu cũ</h3>
        <p class="muted">Ứng dụng đã nạp sẵn ${S.data.weeks.filter((w) => w.legacy).length} tuần lịch cũ. Có thể nhập thêm tệp <code>lich-su.json</code> của bản dòng lệnh; các tuần đã xếp bằng ứng dụng sẽ không bị ghi đè.</p>
        <button data-act="import">Nhập tệp lịch cũ…</button>
      </div>
    </div>`;
}

// ---------- Hỗ trợ ----------
// Hỗ trợ: cột nội dung bên trái, cột số liệu nhanh và mục lục dính bên phải.
function viewHoTro() {
  const titles = [];
  const html = helpBody().replace(/<div class="panel">\s*<h3>(\d+)\. ([^<]*)<\/h3>/g, (m, n, t) => {
    titles.push([n, t]);
    return `<div class="panel" id="help-${n}"><h3>${n}. ${t}</h3>`;
  });
  const toc = `<div class="panel toc"><h3>Mục lục</h3>${titles.map(([n, t]) => `<button data-act="help-go" data-n="${n}">${n}. ${t}</button>`).join("")}</div>`;
  return html
    .replace('<div class="facts">', '<div class="help-wrap"><aside class="help-side"><div class="facts">')
    .replace(/<\/div>\s*<div class="help">/, `</div>${toc}</aside><div class="help">`) + "</div>";
}

function helpBody() {
  const d = S.data;
  const n = d.ring.length;
  // Số người đang có mặt để trực (không tính người đi học, đã chuyển đi…).
  const here = d.ring.filter((p) => !awayOn(p, S.next_monday)).length;
  // Kiểu tịnh tiến bỏ qua người vắng dài ngày, nên vòng chỉ gồm người có mặt.
  const classic = d.main_order !== "spread";
  const turnSize = classic ? here : n;
  const off = Math.max(0, turnSize - 7);
  const order = d.main_order === "spread" ? [5, 0, 1, 2, 6, 3, 4] : [0, 1, 2, 3, 4, 5, 6];
  // Khi có người trong vòng vắng dài ngày, người đang ở lượt nghỉ có thể phải trực thay.
  const restLabel = n > here && !classic ? "nghỉ hoặc trực thay" : "nghỉ";
  const steps = [...order.map((x) => DAY_NAMES[x]), ...Array(off).fill(restLabel)];
  const [a, b, c] = [d.ring[0] || "A", d.ring[1] || "B", d.ring[2] || "C"];
  const we = d.weekend_weight, ho = d.holiday_weight;
  // Số người trực phụ đang áp dụng (theo giai đoạn khai trong Cài đặt) và số người trực mỗi ngày.
  const subs = subBase(S.next_monday);
  const crew = subs + 1;
  const weekendSlots = 8 * crew;
  const tetSlots = 7 * crew;
  const lo = Math.floor(weekendSlots / here), hi = Math.ceil(weekendSlots / here);
  return `
    <h2>Hỗ trợ: phần mềm xếp lịch thế nào?</h2>
    <p class="hint">Các ví dụ dưới đây dùng đúng danh sách và cài đặt hiện tại của phòng.</p>
    <div class="facts">
      <div><b>${here}</b><span>cán bộ đang trực${n > here ? `, ${n - here} người vắng dài ngày` : ""}</span></div>
      <div><b>${crew}</b><span>người trực mỗi ngày: 1 chính, ${subs} phụ</span></div>
      <div><b>1 · ${vn(we)} · ${vn(ho)}</b><span>điểm một ca: ngày thường · cuối tuần · lễ</span></div>
      <div><b>Cộng dồn</b><span>điểm được cân qua nhiều tháng, không xoá mỗi tháng</span></div>
    </div>
    <div class="help">
      <div class="panel">
        <h3>1. Mỗi ngày có ai trực?</h3>
        <p>Mỗi ngày có ${crew} người: 1 người <b>trực chính</b> (hàng “Lịch phòng”) và ${subs} người <b>trực phụ</b>. Một tuần có 7 ca chính và ${7 * subs} ca phụ, tổng ${7 * crew} ca, chia cho ${here} người.</p>
        <p>Số người trực phụ là 1 hoặc 2, do chỉ huy quy định theo từng giai đoạn (khai trong Cài đặt). Các con số ở trang này tính theo quy định đang áp dụng từ tuần ${dmy(S.next_monday)}: ${subs} người trực phụ.${d.sub_periods.length ? ` Hiện đã khai ${d.sub_periods.length} giai đoạn.` : ""}</p>
      </div>

      <div class="panel">
        <h3>2. Trực chính: xoay vòng, không ai phải chọn</h3>
        <p>Vòng xoay có ${turnSize} người${classic && n > here ? ` đang có mặt (${n - here} người vắng dài ngày được bỏ qua)` : ""}. Mỗi người lần lượt đi qua ${steps.length} bước dưới đây, mỗi tuần một bước:</p>
        <p class="flow">${steps.map((x) => `<span class="${x === restLabel ? "off" : ""}">${x}</span>`).join(" → ")} → <i>quay lại từ đầu</i></p>
        <p class="eg"><b>Ví dụ:</b> tuần này ${esc(a)} trực chính ${steps[0]} thì tuần sau trực ${steps[1]}, tuần sau nữa trực ${steps[2]}.</p>
        ${off && (classic || n === here) ? `<p>Vòng xoay có ${turnSize} người mà mỗi tuần chỉ có 7 ca chính, nên mỗi tuần có <b>${off} người đến lượt nghỉ trực chính</b>. Sau ${turnSize} tuần, ai cũng trực chính đủ 7 thứ, mỗi thứ một lần, và nghỉ ${off} tuần.</p>` : ""}
        ${classic ? `<p><b>Tịnh tiến:</b> tuần sau ai cũng lùi một ngày; người vừa trực Chủ nhật được nghỉ; người vào Thứ 2 là người kế tiếp trong danh sách cán bộ${n > here ? ", bỏ qua người đang vắng cả tuần (đi học, công tác dài ngày). Khi họ về, họ vào lại vòng ở lượt Thứ 2 kế tiếp của mình" : ""}.</p>
        <p><b>Khi người đang giữ lượt vắng:</b></p>
        <ul class="notes">
          <li><b>Vắng dài ngày</b> (lỡ hết các ngày trực chính còn lại của lượt, từ 2 ngày trở lên — ví dụ đi học): người đó <b>rời vòng</b>, những người phía sau <b>dồn lên một ngày</b> và người kế tiếp trong danh sách vào Thứ 2. Không ai đang nghỉ lượt phải quay lại trực chính thay.</li>
          <li><b>Vắng ngắn</b> (chỉ lỡ 1 ngày trực chính, ví dụ nghỉ phép vài ngày): người đó giữ lượt; riêng ngày vắng, một người đang nghỉ lượt và ít điểm nhất trực thay.</li>
        </ul>
        <p class="eg"><b>Ví dụ:</b> giả sử ${esc(b)} đang giữ lượt Thứ 4 thì đi học 3 tháng. Tuần sau, người trực Thứ 3 lên thẳng Thứ 5 (thay vì Thứ 4), người trực Thứ 2 lên Thứ 4, và có hai người mới vào Thứ 3, Thứ 2. Những người đã ở Thứ 5 trở đi vẫn lùi đúng một ngày; người vừa trực Chủ nhật vẫn được nghỉ.</p>` : ""}
        ${n > here && !classic ? `<p>Chuỗi trên là lượt gốc. Hiện ${n - here} người trong vòng đang vắng dài ngày, nên thực tế chỉ có ${here} người chia 7 ca chính: <b>mỗi tuần ${Math.max(0, here - 7)} người nghỉ trực chính</b>, không phải ${off}. Khi đến lượt của người vắng, một người đang ở bước “${restLabel}” và ít điểm nhất sẽ trực thay vào đúng thứ đó; vì vậy sau thứ cuối của chuỗi, một người có thể trực một thứ bất kỳ thay vì nghỉ. Phần mềm tránh để người trực thay dính cuối tuần hai tuần liền.</p>` : ""}
        ${!classic && S.data.weeks.some((w) => !w.legacy) ? "<p>Tuần đầu tiên do phần mềm xếp nối tiếp từ lịch cũ nên có thể chưa khớp chuỗi; từ tuần thứ hai trở đi mới theo đúng chuỗi.</p>" : ""}
        ${d.main_order === "spread" ? "<p>Thứ tự này được chọn để hai ca chính cuối tuần (Thứ 7 và Chủ nhật) của một người cách nhau ít nhất 4 tuần.</p>" : "<p>Với thứ tự này, ai trực chính Thứ 7 thì tuần sau trực chính Chủ nhật.</p>"}
      </div>

      <div class="panel">
        <h3>3. Mỗi ca được bao nhiêu điểm?</h3>
        <table class="list" style="max-width:420px">
          <tr><th>Loại ngày</th><th class="num">Điểm một ca</th></tr>
          <tr><td>Ngày thường</td><td class="num">1</td></tr>
          <tr><td>Thứ 7, Chủ nhật</td><td class="num">${vn(we)}</td></tr>
          <tr><td>Ngày lễ đã khai</td><td class="num">${vn(ho)}</td></tr>
        </table>
        <p>Ca chính và ca phụ cùng ngày được điểm như nhau.</p>
        <p class="eg"><b>Ví dụ:</b> trong một tuần, ${esc(a)} trực chính Thứ 3 (1 điểm) và trực phụ Chủ nhật (${vn(we)} điểm) thì được ${vn(1 + we)} điểm. ${esc(b)} trực phụ Thứ 2 và Thứ 5 thì được 2 điểm.</p>
      </div>

      <div class="panel">
        <h3>4. Trực phụ: ai ít điểm thì nhận ca nặng</h3>
        <p>Phần mềm giữ một <b>sổ điểm cộng dồn</b> cho từng người. Khi xếp trực phụ, nó thử rất nhiều cách xếp và chọn cách làm cho điểm cộng dồn của mọi người sát nhau nhất.</p>
        <p class="eg"><b>Ví dụ:</b> trước khi xếp, ${esc(a)} đang có 40 điểm, ${esc(b)} 41 điểm, ${esc(c)} 43 điểm. Tháng tới ${esc(a)} sẽ được xếp nhiều ca cuối tuần hơn, ${esc(c)} được xếp chủ yếu ngày thường, để cuối đợt cả ba cùng quanh mức 51–52 điểm.</p>
        <p>Người đến lượt nghỉ trực chính không được cộng điểm cho lượt nghỉ, nên sẽ được xếp trực phụ nhiều hơn để bù.</p>
        <p><b>Giảm định mức:</b> người làm việc nặng nhọc có thể được chỉ huy cho giảm 10–20%, ghi ở cột “Giảm định mức” trong danh sách cán bộ. Mức giảm có hiệu lực <b>từ tuần chọn ở ô “Áp dụng từ tuần”</b> lúc bấm Lưu (danh sách ghi rõ “từ tuần …”); các tuần trước đó vẫn tính theo mức cũ. Muốn giảm cả những tuần đã xếp thì chọn tuần đó ở ô “Áp dụng từ tuần”, phần mềm sẽ xếp lại từ đó.</p>
        <p class="eg"><b>Ví dụ:</b> ${esc(a)} được giảm 20%. Tháng nào mọi người trực khoảng 10 điểm thì ${esc(a)} chỉ khoảng 8 điểm, tức bớt một ca cuối tuần hoặc hai ca ngày thường. Phần bớt đó chia đều cho những người còn lại.</p>
      </div>

      <div class="panel">
        <h3>5. “Cân theo tháng” nghĩa là gì cho đúng?</h3>
        <p>Phần mềm <b>xếp mỗi lần một tháng</b>, nhưng <b>không bắt điểm trong từng tháng phải bằng nhau</b>, và không xoá điểm về 0 khi sang tháng mới. Cái được cân là <b>điểm cộng dồn</b>.</p>
        <p>Lý do: trong một tháng không thể chia đều tuyệt đối. <b>Ví dụ:</b> tháng 4 tuần có ${weekendSlots} ca cuối tuần, chia cho ${here} người thì người ${lo} ca, người ${hi} ca, tức chênh nhau ${vn((hi - lo) * we)} điểm ngay trong tháng. Người nhận ${lo} ca tháng này sẽ có điểm cộng dồn thấp hơn, nên tháng sau được ưu tiên nhận ${hi} ca.</p>
        <p>Vì vậy xem một tháng riêng lẻ có thể thấy lệch 1,5–3 điểm; xem cộng dồn nhiều tháng thì mọi người sát nhau (thử nghiệm: không quá 2 điểm).</p>
        <p>“Tháng” ở đây là một <b>đợt xếp lịch</b> gồm các tuần trọn vẹn (Thứ 2 đến Chủ nhật) có ngày Thứ 2 nằm trong tháng, nên có thể lấn vài ngày sang tháng sau. <b>Ví dụ:</b> đợt tháng 12/2026 là từ ${periodLabel("2026-12")}; ca ngày 01.01.2027 nằm trong tuần 28.12 – 03.01 nên tính vào đợt này, không tính vào tháng 01. Mục Thống kê luôn ghi rõ mỗi đợt từ ngày nào đến ngày nào.</p>
      </div>

      <div class="panel">
        <h3>6. Ngày lễ: lễ ngắn và lễ dài</h3>
        <p><b>Lễ ngắn</b> (một hai ngày, như Giỗ Tổ, 2/9): mỗi ca tính ${vn(ho)} điểm vào sổ điểm chung, không có gì thêm.</p>
        <p><b>Lễ dài</b> (như Tết): mỗi ca cũng tính ${vn(ho)} điểm vào sổ điểm chung, và còn được đếm vào <b>sổ lễ dài</b>. Sổ này chia đều số ca theo đầu người. Nếu phòng muốn tự phân công Tết thì cứ dùng “Đổi ca trực” để sửa tay; điểm và sổ lễ dài tính cho người thực sự trực.</p>
        <p class="eg"><b>Ví dụ:</b> dịp Tết có 7 ngày lễ, tức ${tetSlots} ca, chia cho ${here} người thì mỗi người ${Math.floor(tetSlots / here)}–${Math.ceil(tetSlots / here)} ca Tết. Ai trực ${Math.ceil(tetSlots / here)} ca Tết năm nay thì Tết sau được ưu tiên xếp ít hơn. Nhờ vậy không có chuyện một người trực Tết nhiều rồi được “trả” bằng vài ngày thường.</p>
      </div>

      <div class="panel">
        <h3>7. Nghỉ trọn cuối tuần và các quy tắc giữ sức</h3>
        <ul class="notes">
          <li><b>Bắt buộc:</b> mỗi ngày, trong ${crew} người trực phải có ít nhất một người xếp loại “Tự chủ tốt”. Người “Cần hỗ trợ” được rải đều các ngày theo tỷ lệ của phòng${d.needs_support.length ? ` (hiện ${d.needs_support.length}/${n} người cần hỗ trợ)` : " (hiện chưa ai được xếp loại cần hỗ trợ)"}. Đổi ca tay cũng không được phá quy tắc này.</li>
          <li>Không ai trực phụ trùng ngày mình trực chính.</li>
          <li><b>Không trực hai ngày liền:</b> ca phụ không nằm sát ca phụ trước, cũng không sát ngày trực chính của cùng một người, kể cả khi vắt qua hai tuần hoặc hai tháng.</li>
          <li>Không để một người trực 2 ca ngày nghỉ trong cùng một tuần.</li>
          <li><b>Ưu tiên nghỉ trọn Thứ 6 – Chủ nhật:</b> mỗi tuần, phần mềm xếp sao cho càng nhiều người không có ca nào trong cả ba ngày Thứ 6, Thứ 7, Chủ nhật càng tốt, và chia đều lượt nghỉ trọn này giữa mọi người. Ba tuần đến lượt trực chính Thứ 6, Thứ 7, Chủ nhật thì không nghỉ trọn được; ngoài ba tuần đó phần mềm cố không để ai chờ lâu (khi chạy thử, chuỗi dài nhất không được nghỉ trọn là 4–5 tuần).</li>
          <li><b>Giãn ca:</b> ngoài cặp Thứ 6 + Chủ nhật nói ở trên, hạn chế hai ca chỉ cách nhau một ngày, và hạn chế trực cách nhật hai lần liền (3 ca trong 5 ngày).</li>
          <li>Hạn chế quá 2 ca trong một tuần${7 * crew > 2 * here ? ` (${7 * crew} ca mỗi tuần chia cho ${here} người thì vẫn sẽ có tuần 3 ca)` : ""}.</li>
        </ul>
        <p class="eg"><b>Ví dụ:</b> người trực Thứ 7 không thể trực Thứ 6 hay Chủ nhật (hai ngày liền). Vì vậy muốn nhiều người nghỉ trọn nhất thì ${crew} người gánh cả Thứ 6 lẫn Chủ nhật, ${crew} người khác trực Thứ 7: chỉ ${2 * crew} người bận, ${here > 2 * crew ? `<b>${here - 2 * crew} người còn lại nghỉ trọn ba ngày</b>` : "không còn ai nghỉ trọn được"}. Nếu chia đều mỗi người một ca thì cả ${Math.min(here, 3 * crew)} người đều dính cuối tuần. Bởi thế trong lịch sẽ thường thấy một người trực cả Thứ 6 lẫn Chủ nhật: đó là chủ ý, tuần khác đến lượt họ nghỉ trọn.</p>
        <p>Dưới mỗi bảng tuần có dòng “Nghỉ trọn Thứ 6 – Chủ nhật tuần này”, và mục Thống kê có cột đếm số lượt nghỉ trọn của từng người.</p>
        <p><b>Khi các quy tắc đụng nhau</b>, phần mềm ưu tiên theo thứ tự: quy tắc bắt buộc → không trực hai ngày liền, không 2 ca ngày nghỉ một tuần → tỷ lệ năng lực mỗi ngày → nghỉ trọn Thứ 6 – Chủ nhật → điểm cộng dồn ngang nhau → giãn ca.</p>
        <p>Riêng tuần có nhiều ngày lễ như Tết thì số ca ngày nghỉ nhiều hơn số người, nên không tránh được việc một người trực 2 ca ngày nghỉ. Tuần có lễ rơi vào Thứ 6 thì cả ba ngày đều là ngày nghỉ, nên hầu như không ai nghỉ trọn được. Khi trực tăng cường đông đến mức mỗi người gần như cách ngày một ca thì cũng không tránh hết được việc trực hai ngày liền.</p>
      </div>

      <div class="panel">
        <h3>8. Nghỉ phép, người mới, lịch cũ</h3>
        <ul class="notes">
          <li><b>Nghỉ phép, việc riêng:</b> khai ở mục “Cán bộ & nghỉ phép”. Người vắng không bị xếp; lỡ một ngày trực chính thì có người trực thay hôm đó. Khi về, người này ít điểm hơn nên được xếp bù dần. Nếu lịch đã xếp rồi thì bấm “Xếp lại từ tuần này”.</li>
          <li><b>Công tác do chỉ huy điều động, đi học dài ngày:</b> cũng khai ở đó nhưng chọn đúng loại. Những ngày này được <b>tính công</b>: mỗi ngày ghi phần điểm bằng một người có mặt, nên khi về không phải trực bù.</li>
          <li><b>Chuyển đi, sắp về:</b> không xoá tên. Bấm “Bắt đầu / kết thúc…” cạnh tên trong danh sách để ghi ngày; ngoài khoảng đó người ấy không bị xếp và tên hiện mờ.</li>
          <li><b>Khi quân số đổi giữa tháng:</b> chọn “Áp dụng từ tuần” trước khi lưu. Các tuần trước đó giữ nguyên, các tuần từ đó trở đi được xếp lại.</li>
          <li><b>Người mới về:</b> bắt đầu ở mức điểm trung bình của phòng, không phải trực bù những tuần chưa có mặt.</li>
          <li><b>Lịch cũ (trước khi dùng phần mềm):</b> chỉ ${vn(d.inherit_pct)}% phần chênh lệch được mang sang. Ví dụ ${esc(a)} trước đây hơn trung bình 2 điểm thì chỉ tính là hơn ${vn(2 * d.inherit_pct / 100)} điểm.</li>
        </ul>
      </div>

      <div class="panel">
        <h3>9. Đổi ca và trực trả</h3>
        <p>Bấm nút <b>⇄ Đổi ca trực</b> ở màn hình Lịch trực và làm theo từng bước. Có hai cách:</p>
        <ul class="notes">
          <li><b>Hai người đổi ca cho nhau:</b> xong ngay, không ai nợ ai.</li>
          <li><b>Nhờ trực thay, trực trả sau:</b> phần mềm ghi lại và nhắc ở khung “Cần trực trả” cho đến khi trả xong.</li>
        </ul>
        <p>Điểm luôn tính cho người thực sự trực. Muốn biết vì sao một người được xếp vào một ca, bấm vào tên người đó trong bảng tuần.</p>
      </div>

      <div class="panel">
        <h3>10. Trực tăng cường và sổ phụ</h3>
        <p>Khi có lệnh trực tăng cường, khai đợt đó ở mục “Cán bộ & nghỉ phép”: theo <b>tỷ lệ quân số có mặt</b> hoặc theo <b>số người mỗi ngày</b>. Bảng tuần sẽ có thêm hàng “Tăng cường”.</p>
        <p class="eg"><b>Ví dụ:</b> tăng cường 50% khi có ${here} người có mặt thì mỗi ngày ${Math.max(crew, Math.ceil(here / 2))} người trực: 1 chính, ${subs} phụ và ${Math.max(0, Math.ceil(here / 2) - crew)} người tăng cường. Nếu lệnh là “mỗi ngày 5 đồng chí” thì chọn cách tính theo số người và nhập 5.</p>
        <p>Ca tăng cường tính điểm như ca thường, nên vẫn nằm trong điểm chung và được chia đều. <b>Sổ phụ</b> trong mục Thống kê ghi riêng cho từng người: số ca tăng cường, số ngày công tác, số ngày đi học và điểm được ghi công.</p>
      </div>
    </div>`;
}

const VIEWS = { lich: viewLich, canbo: viewCanBo, thongke: viewThongKe, nhatky: viewNhatKy, caidat: viewCaiDat, hotro: viewHoTro };

function render() {
  document.querySelectorAll("#nav button").forEach((b) => b.classList.toggle("on", b.dataset.tab === ui.tab));
  $("#main").innerHTML = VIEWS[ui.tab]();
  $("#wizard").innerHTML = viewWizard();
  const due = S ? openDebts().length : 0;
  $("#nav [data-tab=lich]").innerHTML = "Lịch trực" + (due ? ` <span class="count" title="Số ca cần trực trả">${due}</span>` : "");
}

// Hỏi phần Rust vì sao người trong ô đang chọn được xếp trực, rồi vẽ lại khi có câu trả lời.
async function loadExplain(cell) {
  try {
    const result = await invoke("explain_cell", { target: cell });
    if (!sameCell(ui.pick, cell)) return;
    ui.explain = result;
    render();
  } catch (e) {
    toast(String(e), true);
  }
}

function clearPick() {
  ui.pick = ui.explain = null;
}

async function exportExcel(mondays) {
  try {
    const path = await invoke("export_excel", { mondays });
    if (path) toast("Đã xuất: " + path);
  } catch (e) {
    toast(String(e), true);
  }
}

const ACTIONS = {
  goto: (el) => { ui.monday = el.dataset.monday; render(); $("#main").scrollTop = 0; },
  prev: () => shiftWeek(-1),
  next: () => shiftWeek(1),
  gen: async () => { if (await call("generate_month")) { ui.monday = null; clearPick(); render(); } },
  regen: async () => {
    const later = S.data.weeks.filter((w) => w.monday >= ui.monday).length;
    if (await confirmBox(`Xếp lại ${later} tuần, từ tuần ${dm(ui.monday)} trở đi? Các tuần trước giữ nguyên; các lần đổi ca trong những tuần xếp lại sẽ bị bỏ.`)) {
      clearPick();
      call("reschedule_from", { monday: ui.monday });
    }
  },
  del: async () => { if (await confirmBox(`Xoá đợt cuối cùng (${periodLabel(S.data.weeks[S.data.weeks.length - 1].monday)}) khỏi lịch? Các lần đổi ca trong đợt đó cũng bị xoá.`)) { clearPick(); ui.monday = null; call("delete_last"); } },
  "xls-week": () => exportExcel([ui.monday]),
  "print-month": (el) => printMonth(el.dataset.ym),
  backup: async () => {
    try {
      const path = await invoke("backup_data", { name: `xeplichtruc-sao-luu-${todayIso()}.json` });
      if (path) toast("Đã sao lưu: " + path);
    } catch (e) {
      toast(String(e), true);
    }
  },
  restore: async () => {
    if (!(await confirmBox("Khôi phục sẽ thay toàn bộ lịch, danh sách cán bộ và cài đặt hiện tại bằng dữ liệu trong tệp sao lưu. Tiếp tục?"))) return;
    if (await call("restore_data")) { ui.monday = null; ui.subPeriods = null; clearPick(); render(); }
  },
  pts: (el) => { ui.ptsOpen = ui.ptsOpen === el.dataset.name ? null : el.dataset.name; render(); },
  "pts-all": (el) => { ui.ptsAllOpen = ui.ptsAllOpen === el.dataset.name ? null : el.dataset.name; render(); },
  "xls-all": () => exportExcel(S.data.weeks.map((w) => w.monday)),
  "save-note": () => call("set_week_note", { monday: ui.monday, note: $("#week-note").value }),
  pick: (el) => {
    const cell = JSON.parse(el.dataset.cell);
    const same = sameCell(ui.pick, cell);
    clearPick();
    if (!same) {
      ui.pick = cell;
      loadExplain(cell);
    }
    render();
  },
  "pick-close": () => { clearPick(); render(); },

  // Trình hướng dẫn đổi ca
  "wiz-open": (el) => {
    const preset = el.dataset.preset && ui.pick;
    ui.wiz = preset
      ? { step: "partner", who: cellName(ui.pick), cell: ui.pick, history: [] }
      : { step: "who", history: [] };
    render();
  },
  "wiz-close": () => { ui.wiz = null; render(); },
  "wiz-back": () => {
    const h = ui.wiz.history;
    ui.wiz = { ...h[h.length - 1], history: h.slice(0, -1) };
    render();
  },
  "wiz-who": (el) => wizGo("shift", { who: JSON.parse(el.dataset.v) }),
  "wiz-shift": (el) => wizGo("partner", { cell: JSON.parse(el.dataset.v) }),
  "wiz-partner": (el) => wizGo("how", { partner: JSON.parse(el.dataset.v) }),
  "wiz-other": (el) => wizGo("confirm", { other: JSON.parse(el.dataset.v), owe: false }),
  "wiz-owe": (el) => { ui.wiz.owe = JSON.parse(el.dataset.v); render(); },
  "wiz-cover": () => wizGo("confirm", { other: null }),
  "wiz-pay": (el) => {
    const d = S.data.debts.find((x) => x.id === ui.wiz.debt);
    wizGo("confirm", { cell: JSON.parse(el.dataset.v), who: d.debtor, partner: d.creditor });
  },
  "wiz-ok": async () => {
    const z = ui.wiz;
    const note = $("#wiz-note").value.trim();
    const ok = z.debt
      ? await call("settle_debt", { id: z.debt, target: z.cell, note })
      : z.other
        ? await call("swap_cells", { a: z.cell, b: z.other, note })
        : await call("replace_cell", { target: z.cell, name: z.partner, note, owe: z.owe });
    if (ok) {
      ui.monday = z.cell.monday;
      ui.wiz = null;
      clearPick();
      toast("Đã đổi ca xong.");
      render();
    }
  },
  "debt-pay": (el) => { ui.wiz = { step: "payback", debt: +el.dataset.id, history: [] }; render(); },
  "debt-skip": async (el) => {
    if (await confirmBox("Ghi nhận hai người đã tự thu xếp, không cần ứng dụng nhắc trực trả nữa?")) call("settle_debt", { id: +el.dataset.id, target: null, note: "" });
  },

  "staff-more": (el) => { ui.staffOpen = ui.staffOpen === el.dataset.name ? null : el.dataset.name; render(); },
  "help-go": (el) => document.getElementById(`help-${el.dataset.n}`).scrollIntoView({ behavior: "smooth", block: "start" }),
  up: (el) => moveStaff(+el.dataset.i, -1),
  down: (el) => moveStaff(+el.dataset.i, 1),
  rm: (el) => { ui.staff.splice(+el.dataset.i, 1); render(); },
  add: () => {
    const name = $("#new-name").value.trim();
    if (!name) return;
    if (ui.staff.some((p) => p.name === name)) return toast("Tên đã có trong danh sách.", true);
    ui.staff.push({ name, weak: false, start: "", end: "", relief: 0 });
    render();
  },
  bulk: () => {
    ui.staff = $("#bulk").value.split("\n").map((l) => l.trim()).filter(Boolean)
      .map((name) => ui.staff.find((p) => p.name === name) || { name, weak: false, start: "", end: "", relief: 0 });
    render();
  },
  "staff-reset": () => { ui.staff = null; render(); },
  "staff-save": async () => {
    const ring = ui.staff.map((p) => p.name);
    const subOnly = [];
    const needsSupport = ui.staff.filter((p) => p.weak).map((p) => p.name);
    const relief = ui.staff.filter((p) => p.relief > 0).map((p) => ({ name: p.name, percent: p.relief }));
    const service = ui.staff.filter((p) => p.start || p.end).map((p) => ({ name: p.name, start: p.start || null, end: p.end || null }));
    const from = $("#staff-from").value || null;
    if (from && !(await confirmBox(`Áp dụng danh sách mới từ tuần ${dm(from)} và xếp lại các tuần từ đó trở đi? Các lần đổi ca trong những tuần đó sẽ bị bỏ.`))) return;
    if (await call("set_staff", { ring, subOnly, needsSupport, service, relief, from })) { ui.staff = null; render(); }
  },
  "ab-add": () => call("add_absence", { absence: { name: $("#ab-name").value, from: $("#ab-from").value, to: $("#ab-to").value, note: $("#ab-note").value.trim(), kind: $("#ab-kind").value } }),
  "boost-add": () => {
    const value = +$("#boost-value").value;
    const byCount = $("#boost-mode").value === "count";
    call("add_boost", { boost: { from: $("#boost-from").value, to: $("#boost-to").value || $("#boost-from").value, percent: byCount ? 0 : value, count: byCount ? value : 0, note: $("#boost-note").value.trim() } });
  },
  "boost-rm": (el) => call("remove_boost", { index: +el.dataset.i }),
  "sp-add": () => { spDraft().push({ from: S.next_monday, to: "", count: 1, note: "" }); keepSettingsInputs(render); },
  "sp-rm": (el) => { spDraft().splice(+el.dataset.i, 1); keepSettingsInputs(render); },
  "sp-reset": () => { ui.subPeriods = null; keepSettingsInputs(render); },
  "sp-save": async () => {
    if (spDraft().some((x) => !x.from)) return toast("Mỗi giai đoạn cần có ngày bắt đầu.", true);
    if (await call("set_sub_periods", { periods: spDraft() })) { ui.subPeriods = null; render(); }
  },
  "ab-rm": (el) => call("remove_absence", { index: +el.dataset.i }),

  "hol-add": () => {
    const name = $("#hol-name").value.trim() || "Ngày lễ khác";
    const from = $("#hol-from").value;
    const to = $("#hol-to").value || from;
    if (!from || to < from) return toast("Hãy chọn ngày bắt đầu, và ngày kết thúc không trước ngày bắt đầu.", true);
    const rest = ui.holidays.filter((h) => h.date < from || h.date > to);
    const long = $("#hol-kind").value === "long";
    for (let d = from; d <= to; d = addDays(d, 1)) rest.push({ date: d, name, long });
    ui.holidays = rest;
    keepSettingsInputs(render);
  },
  "hol-rm": (el) => { ui.holidays = ui.holidays.filter((h) => h.name !== el.dataset.name); keepSettingsInputs(render); },
  "set-save": async () => {
    const args = { weekendWeight: +$("#set-weekend").value, holidayWeight: +$("#set-holiday").value, inheritPct: +$("#set-pct").value, holidays: ui.holidays, mainOrder: $("#set-order").value };
    if (await call("set_settings", args)) { ui.holidays = null; render(); }
  },
  import: () => call("import_legacy"),
};

// Vẽ lại phần cài đặt mà không làm mất giá trị người dùng đang chỉnh dở.
function keepSettingsInputs(redraw) {
  const [w, h, p, o] = [$("#set-weekend").value, $("#set-holiday").value, $("#set-pct").value, $("#set-order").value];
  redraw();
  $("#set-order").value = o;
  $("#set-weekend").value = w;
  $("#set-holiday").value = h;
  $("#set-pct").value = p;
  $("#pct-label").textContent = p + "%";
}

function shiftWeek(step) {
  const weeks = S.data.weeks;
  const i = weeks.findIndex((w) => w.monday === ui.monday) + step;
  if (i >= 0 && i < weeks.length) ui.monday = weeks[i].monday;
  render();
}

function moveStaff(i, step) {
  const s = ui.staff;
  [s[i], s[i + step]] = [s[i + step], s[i]];
  render();
}

document.addEventListener("click", (e) => {
  const tab = e.target.closest("[data-tab]");
  if (tab) {
    ui.tab = tab.dataset.tab;
    ui.staff = ui.holidays = null;
    return render();
  }
  const el = e.target.closest("[data-act]");
  if (!el || el.disabled) return;
  e.preventDefault();
  ACTIONS[el.dataset.act](el);
});

document.addEventListener("change", (e) => {
  const kind = e.target.dataset.change;
  if (kind === "week") { ui.monday = e.target.value; render(); }
  if (kind === "rank") ui.staff[+e.target.dataset.i].weak = e.target.value === "weak";
  if (kind === "sp") {
    const row = spDraft()[+e.target.dataset.i];
    row[e.target.dataset.f] = e.target.dataset.f === "count" ? +e.target.value : e.target.value;
    keepSettingsInputs(render);
  }
  if (kind === "relief") ui.staff[+e.target.dataset.i].relief = +e.target.value || 0;
  if (kind === "svc-start") { ui.staff[+e.target.dataset.i].start = e.target.value; render(); }
  if (kind === "svc-end") { ui.staff[+e.target.dataset.i].end = e.target.value; render(); }
  if (kind === "month") { ui.month = e.target.value; render(); }

});

// Nhớ mục nào đang mở để lần vẽ lại sau không tự gập.
document.addEventListener("toggle", (e) => {
  const key = e.target.dataset && e.target.dataset.fold;
  if (key) ui.open[key] = e.target.open;
}, true);

document.addEventListener("input", (e) => {
  if (e.target.id === "set-pct") $("#pct-label").textContent = e.target.value + "%";
});

invoke("get_state").then((s) => { S = s; render(); }).catch((e) => toast(String(e), true));
