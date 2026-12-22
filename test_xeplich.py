"""Chạy: python3 -m unittest test_xeplich -v"""
import copy
import json
import unittest
from datetime import date, timedelta
from pathlib import Path

import xeplich

GOC = Path(__file__).resolve().parent
CAU_HINH = json.loads((GOC / "cau-hinh.json").read_text(encoding="utf-8"))
CAU_HINH["nghi"] = []  # tệp mẫu khai sẵn hai người đi học cho app; các bài dưới đây thử với đủ quân số
LICH_SU = json.loads((GOC / "lich-su.json").read_text(encoding="utf-8"))
TUAN_MOI = date(2026, 12, 28)


def mo_phong(ch, lich_su, thu2, so_tuan):
    lich_su = list(lich_su)
    for i in range(so_tuan):
        lich_su.append(xeplich.xep_tuan(ch, lich_su, thu2 + timedelta(days=7 * i)))
    return lich_su


class XepLichTest(unittest.TestCase):
    def test_vong_xoay_khop_lich_mau(self):
        # Tuần 21.12 có một ca đổi tay (Lâm trực thay Tâm ngày Thứ 6).
        for t in LICH_SU:
            hang = xeplich.chinh_theo_vong(CAU_HINH, date.fromisoformat(t["thu2"]))
            khac = [d for d in range(7) if hang[d] != t["chinh"][d]]
            self.assertEqual(khac, [4] if t["thu2"] == "2026-12-21" else [])

    def test_rang_buoc_va_cong_bang(self):
        nguoi = CAU_HINH["vong_truc_chinh"]
        ls = mo_phong(CAU_HINH, LICH_SU, TUAN_MOI, 22)
        for t in ls[len(LICH_SU):]:
            hs = xeplich.he_so_tuan(CAU_HINH, date.fromisoformat(t["thu2"]))
            ca = dict.fromkeys(nguoi, 0)
            nghi = dict.fromkeys(nguoi, 0)
            for d in range(7):
                hom_nay = [t["chinh"][d]] + t["phu"][d]
                self.assertEqual(len(set(hom_nay)), 3, t)
                for p in hom_nay:
                    ca[p] += 1
                    nghi[p] += hs[d] > 1
            self.assertTrue(all(1 <= c <= 2 for c in ca.values()), (t, ca))
            # Tuần Tết có nhiều ca ngày nghỉ hơn số người: không tránh được có người 2 ca ngày nghỉ.
            if sum(h > 1 for h in hs) * 3 <= len(nguoi):
                self.assertLessEqual(max(nghi.values()), 1, (t, nghi))
        diem = xeplich.tich_luy(CAU_HINH, ls, nguoi)
        self.assertLessEqual(max(diem.values()) - min(diem.values()), 2, diem)

    def test_nguoi_nghi_khong_bi_xep(self):
        ch = copy.deepcopy(CAU_HINH)
        ch["nghi"] = [{"ten": "Sơn", "tu": "2026-12-28", "den": "2027-01-03"}]
        t = xeplich.xep_tuan(ch, LICH_SU, TUAN_MOI)
        self.assertNotIn("Sơn", t["chinh"] + [p for c in t["phu"] for p in c])
        self.assertEqual(len(set(t["chinh"])), 7)

    def test_doi_danh_sach_giu_nhip_va_bu_diem(self):
        ch = copy.deepcopy(CAU_HINH)
        cu = xeplich.chinh_theo_vong(ch, TUAN_MOI)
        vong = [p for p in ch["vong_truc_chinh"] if p != "Giang"] + ["An"]
        xeplich.dat_can_bo(ch, vong, ["Yến"], LICH_SU, TUAN_MOI)
        # Thêm/bớt người giữa vòng buộc phải lệch vài ô; phần còn lại giữ nguyên ngày.
        moi = xeplich.chinh_theo_vong(ch, TUAN_MOI)
        self.assertGreaterEqual(sum(a == b for a, b in zip(moi, cu)), 5)
        self.assertEqual(ch["diem_bu"]["An"], ch["diem_bu"]["Yến"])
        self.assertGreater(ch["diem_bu"]["An"], 20)
        ls = mo_phong(ch, LICH_SU, TUAN_MOI, 3)
        for t in ls[-3:]:
            self.assertNotIn("Yến", t["chinh"])
            self.assertNotIn("Giang", t["chinh"] + [p for c in t["phu"] for p in c])


if __name__ == "__main__":
    unittest.main()
