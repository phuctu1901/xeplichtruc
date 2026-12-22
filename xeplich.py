#!/usr/bin/env python3
"""Xếp lịch trực tuần: 1 người trực chính (lịch phòng) + 2 người trực phụ mỗi ngày.

Trực chính: xoay vòng cố định, mỗi tuần mỗi người lùi sang ngày kế tiếp.
Trực phụ:   tối ưu có ràng buộc (không trùng ngày trực chính, giới hạn ca/tuần,
            tránh trực hai ngày liền, chia đều ĐIỂM trực — ca rơi vào Thứ 7, CN,
            ngày lễ được tính hệ số cao hơn ngày thường).
Chi tiết: docs/thuat-toan.md
"""
import argparse
import json
import math
import random
import sys
from datetime import date, timedelta
from pathlib import Path

THU_MUC = Path(__file__).resolve().parent
TEN_THU = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"]
CA_TOI_DA_TUAN = 2    # tự nới khi không đủ người
SO_CA_TUAN = 21       # 7 ca chính + 14 ca phụ

# Trọng số hàm chi phí (càng lớn càng bị tránh).
P_VUOT_CA = 1000      # mỗi ca vượt quá giới hạn ca trong tuần
P_THIEU_CA = 30       # bình phương số ca còn thiếu so với mức tuần
P_LIEN_NGAY = 8       # hai ca ở hai ngày liền nhau
P_CACH_1_NGAY = 2     # hai ca chỉ cách nhau một ngày
P_DIEM = 3            # cân bằng điểm trực tích luỹ (ngày nghỉ nhân hệ số)
P_HAI_NGAY_NGHI = 25  # một người dính từ 2 ca ngày nghỉ trong cùng tuần
P_GIU_NHIP = 3        # thưởng khi ca phụ lùi đúng 1 ngày so với tuần trước


def doc_json(duong_dan, mac_dinh=None):
    if not duong_dan.exists():
        if mac_dinh is None:
            sys.exit(f"Không tìm thấy {duong_dan}")
        return mac_dinh
    return json.loads(duong_dan.read_text(encoding="utf-8"))


def kiem_tra_cau_hinh(ch):
    vong, chi_phu = ch["vong_truc_chinh"], ch.get("chi_truc_phu", [])
    if len(set(vong + chi_phu)) != len(vong) + len(chi_phu):
        sys.exit("Cấu hình có tên bị trùng.")
    if date.fromisoformat(ch["moc_thu2"]).weekday() != 0:
        sys.exit("moc_thu2 phải là ngày Thứ 2.")
    if len(vong) < 7:
        sys.exit("Vòng trực chính cần ít nhất 7 người.")
    if ch.get("he_so_ngay_nghi", 2) < 1:
        sys.exit("he_so_ngay_nghi phải từ 1 trở lên.")
    for n in ch.get("nghi", []):
        if n["ten"] not in vong + chi_phu:
            sys.exit(f"Mục nghỉ có tên lạ: {n['ten']}")


def vang(ch, ten, ngay):
    return any(n["ten"] == ten and
               date.fromisoformat(n["tu"]) <= ngay <= date.fromisoformat(n["den"])
               for n in ch.get("nghi", []))


def chinh_theo_vong(ch, thu2):
    """Hàng trực chính thuần theo vòng xoay (chưa xét nghỉ)."""
    vong = ch["vong_truc_chinh"]
    tuan = (thu2 - date.fromisoformat(ch["moc_thu2"])).days // 7
    return [vong[(tuan - d) % len(vong)] for d in range(7)]


def ngay_nghi(ch, ngay):
    """Thứ 7, Chủ nhật hoặc ngày lễ khai trong cấu hình."""
    return ngay.weekday() >= 5 or ngay.isoformat() in ch.get("ngay_le", [])


def he_so_tuan(ch, thu2):
    """Điểm của một ca theo từng ngày trong tuần."""
    hs = ch.get("he_so_ngay_nghi", 2)
    return [hs if ngay_nghi(ch, thu2 + timedelta(days=d)) else 1 for d in range(7)]


def tich_luy(ch, lich_su, nguoi):
    """Điểm trực tích luỹ của mỗi người (kể cả điểm bù của người mới vào)."""
    diem = {p: ch.get("diem_bu", {}).get(p, 0) for p in nguoi}
    for t in lich_su:
        hs = he_so_tuan(ch, date.fromisoformat(t["thu2"]))
        for d in range(7):
            for p in [t["chinh"][d]] + t["phu"][d]:
                if p in diem:
                    diem[p] += hs[d]
    return diem


def tuan_truoc(lich_su, thu2):
    truoc = (thu2 - timedelta(days=7)).isoformat()
    return next((t for t in lich_su if t["thu2"] == truoc), None)


def xep_truc_chinh(ch, thu2, tong):  # tong: điểm tích luỹ
    """Theo vòng; ai nghỉ thì người không có ca chính tuần này, ít ca nhất, trực thay."""
    vong = ch["vong_truc_chinh"]
    chinh = chinh_theo_vong(ch, thu2)
    for d in range(7):
        ngay = thu2 + timedelta(days=d)
        if not vang(ch, chinh[d], ngay):
            continue
        ung_vien = [p for p in vong if p not in chinh and not vang(ch, p, ngay)]
        if not ung_vien:
            sys.exit(f"Không còn ai trực chính thay {chinh[d]} ngày {ngay:%d.%m}.")
        chinh[d] = min(ung_vien, key=lambda p: (tong[p], vong.index(p)))
    return chinh


def xep_tuan(ch, lich_su, thu2):
    """Xếp một tuần bắt đầu từ `thu2`, dựa trên các tuần trước đó trong lich_su."""
    nguoi = ch["vong_truc_chinh"] + ch.get("chi_truc_phu", [])
    lich_su = [t for t in lich_su if t["thu2"] < thu2.isoformat()]
    tong = tich_luy(ch, lich_su, nguoi)
    nen_tong = min(tong.values())
    hs = he_so_tuan(ch, thu2)
    chinh = xep_truc_chinh(ch, thu2, tong)

    # Ai có thể trực phụ từng ngày.
    duoc = [[p for p in nguoi
             if p != chinh[d] and not vang(ch, p, thu2 + timedelta(days=d))]
            for d in range(7)]
    for d in range(7):
        if len(duoc[d]) < 2:
            sys.exit(f"Ngày {thu2 + timedelta(days=d):%d.%m} không đủ 2 người trực phụ.")
    so_ngay_ranh = {p: sum(p in duoc[d] for d in range(7)) for p in nguoi}
    co_mat = sum(so_ngay_ranh[p] > 0 or p in chinh for p in nguoi)
    ca_toi_da = max(CA_TOI_DA_TUAN, math.ceil(SO_CA_TUAN / co_mat))
    muc_tuan = {p: min(ca_toi_da, so_ngay_ranh[p] + (p in chinh)) for p in nguoi}

    # Các ca cố định quanh tuần này: chính tuần này, Thứ 7/CN tuần trước, Thứ 2/3 tuần sau.
    co_dinh = {p: [] for p in nguoi}
    for d, p in enumerate(chinh):
        co_dinh[p].append(d)
    truoc = tuan_truoc(lich_su, thu2)
    nhip = [set() for _ in range(7)]  # người trực phụ hôm trước đó của tuần trước
    if truoc:
        for d in (5, 6):
            for p in [truoc["chinh"][d]] + truoc["phu"][d]:
                if p in co_dinh:
                    co_dinh[p].append(d - 7)
        for d in range(1, 7):
            nhip[d] = set(truoc["phu"][d - 1])
    sau = chinh_theo_vong(ch, thu2 + timedelta(days=7))
    for d in (0, 1):
        co_dinh[sau[d]].append(7 + d)
    so_chinh = {p: chinh.count(p) for p in nguoi}

    def chi_phi(phu):
        ngay_truc = {p: list(v) for p, v in co_dinh.items()}
        so_phu = dict.fromkeys(nguoi, 0)
        diem_tuan = dict.fromkeys(nguoi, 0)
        so_nghi = dict.fromkeys(nguoi, 0)
        diem = 0
        for d in range(7):
            for p in phu[d] + [chinh[d]]:
                diem_tuan[p] += hs[d]
                so_nghi[p] += hs[d] > 1
            for p in phu[d]:
                ngay_truc[p].append(d)
                so_phu[p] += 1
                if p in nhip[d]:
                    diem -= P_GIU_NHIP
        for p in nguoi:
            ca = so_chinh[p] + so_phu[p]
            if ca > ca_toi_da:
                diem += P_VUOT_CA * (ca - ca_toi_da)
            elif ca < muc_tuan[p]:
                diem += P_THIEU_CA * (muc_tuan[p] - ca) ** 2
            diem += P_DIEM * (tong[p] - nen_tong + diem_tuan[p]) ** 2
            if so_nghi[p] > 1:
                diem += P_HAI_NGAY_NGHI * (so_nghi[p] - 1)
            ds = sorted(ngay_truc[p])
            for a, b in zip(ds, ds[1:]):
                if b - a == 1:
                    diem += P_LIEN_NGAY
                elif b - a == 2:
                    diem += P_CACH_1_NGAY
        return diem

    # Tôi luyện mô phỏng; hạt giống theo ngày nên chạy lại ra đúng kết quả cũ.
    rng = random.Random(thu2.toordinal())
    tot_nhat, diem_tot = None, math.inf
    for _ in range(4):
        phu = [rng.sample(duoc[d], 2) for d in range(7)]
        diem = chi_phi(phu)
        buoc = 6000
        for i in range(buoc):
            nhiet = 20 * (0.01 ** (i / buoc))
            d, k = rng.randrange(7), rng.randrange(2)
            cu = phu[d][k]
            if rng.random() < 0.5:
                moi = rng.choice(duoc[d])
                if moi in phu[d]:
                    continue
                phu[d][k] = moi
                hoan = lambda: phu[d].__setitem__(k, cu)
            else:
                d2, k2 = rng.randrange(7), rng.randrange(2)
                cu2 = phu[d2][k2]
                if d2 == d or cu2 in phu[d] or cu in phu[d2] \
                        or cu2 not in duoc[d] or cu not in duoc[d2]:
                    continue
                phu[d][k], phu[d2][k2] = cu2, cu
                hoan = lambda: (phu[d].__setitem__(k, cu), phu[d2].__setitem__(k2, cu2))
            moi_diem = chi_phi(phu)
            if moi_diem <= diem or rng.random() < math.exp((diem - moi_diem) / nhiet):
                diem = moi_diem
                if diem < diem_tot:
                    tot_nhat, diem_tot = [list(c) for c in phu], diem
            else:
                hoan()
    return {"thu2": thu2.isoformat(), "chinh": chinh, "phu": tot_nhat}


def in_bang(tuan, tsv=False):
    thu2 = date.fromisoformat(tuan["thu2"])
    dau = [f"{TEN_THU[d]} ({thu2 + timedelta(days=d):%d.%m})" for d in range(7)] + ["Ghi chú"]
    hang = [dau,
            tuan["chinh"] + ["Lịch phòng"],
            [", ".join(c) for c in tuan["phu"]] + ["Phụ"]]
    if tsv:
        print("\n".join("\t".join(h) for h in hang))
        return
    rong = [max(len(h[c]) for h in hang) for c in range(8)]
    ke = "+" + "+".join("-" * (r + 2) for r in rong) + "+"
    print(ke)
    for h in hang:
        print("| " + " | ".join(o.ljust(r) for o, r in zip(h, rong)) + " |")
        print(ke)


def in_thong_ke(ch, lich_su):
    nguoi = ch["vong_truc_chinh"] + ch.get("chi_truc_phu", [])
    dem = {p: [0, 0, 0] for p in nguoi}  # chính, phụ, ngày nghỉ
    for t in lich_su:
        hs = he_so_tuan(ch, date.fromisoformat(t["thu2"]))
        for d in range(7):
            for vai, p in [(0, t["chinh"][d])] + [(1, x) for x in t["phu"][d]]:
                if p in dem:
                    dem[p][vai] += 1
                    dem[p][2] += hs[d] > 1
    diem = tich_luy(ch, lich_su, nguoi)
    print(f"{'Tên':<10}{'Chính':>6}{'Phụ':>5}{'Tổng ca':>9}{'Ngày nghỉ':>11}{'Điểm':>7}")
    for p, (c, f, w) in dem.items():
        print(f"{p:<10}{c:>6}{f:>5}{c + f:>9}{w:>11}{diem[p]:>7g}")


def doc_danh_sach(gia_tri):
    """Danh sách từ chuỗi 'A, B, C', từ tệp (mỗi dòng một tên) hoặc gõ trực tiếp ('-')."""
    if gia_tri == "-":
        print("Nhập tên cán bộ theo thứ tự xoay vòng, mỗi dòng một người.\n"
              "Thêm dấu * sau tên nếu chỉ trực phụ. Dòng trống để kết thúc.")
        dong = []
        while True:
            try:
                x = input(f"{len(dong) + 1}. ").strip()
            except EOFError:
                break
            if not x:
                break
            dong.append(x)
    elif Path(gia_tri).is_file():
        dong = Path(gia_tri).read_text(encoding="utf-8").splitlines()
    else:
        dong = gia_tri.split(",")
    vong, chi_phu = [], []
    for x in (d.strip() for d in dong):
        if x.endswith("*"):
            chi_phu.append(x[:-1].strip())
        elif x:
            vong.append(x)
    return vong, chi_phu


def dat_can_bo(ch, vong_moi, chi_phu_moi, lich_su, thu2):
    """Thay danh sách cán bộ kể từ tuần `thu2`, giữ nhịp xoay vòng đang chạy.

    Vòng mới được xoay sao cho hàng trực chính tuần `thu2` khớp nhiều nhất với
    hàng mà vòng cũ lẽ ra cho ra; người mới nhận điểm bù bằng trung bình tập thể
    để không phải "trả nợ" những tuần chưa tham gia.
    """
    cu = ch["vong_truc_chinh"] + ch.get("chi_truc_phu", [])
    hang_cu = chinh_theo_vong(ch, thu2)
    n = len(vong_moi)
    xoay = [vong_moi[k:] + vong_moi[:k] for k in range(n)]
    vong = max(xoay, key=lambda v: sum(v[-d % n] == hang_cu[d] for d in range(7)))

    truoc = [t for t in lich_su if t["thu2"] < thu2.isoformat()]
    con_lai = [p for p in vong_moi + chi_phu_moi if p in cu]
    diem = tich_luy(ch, truoc, con_lai)
    trung_binh = round(sum(diem.values()) / len(diem), 1) if diem else 0
    bu = {p: v for p, v in ch.get("diem_bu", {}).items() if p in con_lai}
    for p in vong_moi + chi_phu_moi:
        if p not in cu and trung_binh:
            bu[p] = trung_binh

    ch.update(moc_thu2=thu2.isoformat(), vong_truc_chinh=vong,
              chi_truc_phu=chi_phu_moi, diem_bu=bu)
    ch["nghi"] = [x for x in ch.get("nghi", []) if x["ten"] in vong + chi_phu_moi]


def main():
    ap = argparse.ArgumentParser(description="Xếp lịch trực tuần (mặc định chỉ xem trước).")
    ap.add_argument("--tu", help="Thứ 2 bắt đầu (YYYY-MM-DD); mặc định là tuần kế tiếp lịch sử")
    ap.add_argument("--tuan", type=int, default=1, help="số tuần cần xếp")
    ap.add_argument("--luu", action="store_true", help="ghi kết quả vào lịch sử")
    ap.add_argument("--tsv", action="store_true", help="in dạng tab để dán vào Excel")
    ap.add_argument("--thong-ke", action="store_true", help="in số ca, điểm mỗi người đã trực")
    ap.add_argument("--can-bo", metavar="DS",
                    help="đặt danh sách cán bộ theo thứ tự xoay vòng: 'A, B, C', đường dẫn "
                         "tệp (mỗi dòng một tên) hoặc '-' để gõ; tên có dấu * chỉ trực phụ")
    ap.add_argument("--cau-hinh", type=Path, default=THU_MUC / "cau-hinh.json")
    ap.add_argument("--lich-su", type=Path, default=THU_MUC / "lich-su.json")
    a = ap.parse_args()

    ch = doc_json(a.cau_hinh)
    kiem_tra_cau_hinh(ch)
    lich_su = sorted(doc_json(a.lich_su, []), key=lambda t: t["thu2"])
    if a.thong_ke:
        in_thong_ke(ch, lich_su)
        return
    if a.tu:
        thu2 = date.fromisoformat(a.tu)
        if thu2.weekday() != 0:
            sys.exit("--tu phải là ngày Thứ 2.")
    elif lich_su:
        thu2 = date.fromisoformat(lich_su[-1]["thu2"]) + timedelta(days=7)
    else:
        thu2 = date.fromisoformat(ch["moc_thu2"])

    if a.can_bo:
        vong, chi_phu = doc_danh_sach(a.can_bo)
        dat_can_bo(ch, vong, chi_phu, lich_su, thu2)
        kiem_tra_cau_hinh(ch)
        a.cau_hinh.write_text(json.dumps(ch, ensure_ascii=False, indent=2) + "\n",
                              encoding="utf-8")
        print(f"Đã cập nhật danh sách {len(vong) + len(chi_phu)} cán bộ "
              f"(áp dụng từ tuần {thu2:%d.%m.%Y}).\n")

    for i in range(a.tuan):
        tuan = xep_tuan(ch, lich_su, thu2 + timedelta(days=7 * i))
        lich_su = sorted([t for t in lich_su if t["thu2"] != tuan["thu2"]] + [tuan],
                         key=lambda t: t["thu2"])
        in_bang(tuan, a.tsv)
        print()
    if a.luu:
        a.lich_su.write_text(json.dumps(lich_su, ensure_ascii=False, indent=1) + "\n",
                             encoding="utf-8")
        print(f"Đã lưu vào {a.lich_su}")
    else:
        print("(Xem trước — thêm --luu để ghi vào lịch sử.)")


if __name__ == "__main__":
    main()
