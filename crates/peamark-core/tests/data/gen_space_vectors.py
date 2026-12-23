"""Sinh `space_vectors.json`: kết quả của NGUYÊN VĂN thuật toán chọn trong PeaTools.py (`run_optimize`, dòng 2609-2632,
APP_VERSION 1.00) trên dữ liệu ngẫu nhiên có hạt giống cố định. Test `matches_python_reference_vectors` (tools/space.rs)
so kết quả của bản Rust với file này. Chạy lại: `python3 gen_space_vectors.py` (không cần thư viện ngoài)."""
import json, math, os, random

def python_select(sizes, limit_bytes, sequential):
    pool = [{'size': s, 'idx': i} for i, s in enumerate(sizes)]
    if sequential:
        res_list = []; total = 0
        for item in pool:
            if total + item['size'] <= limit_bytes:
                res_list.append(item); total += item['size']
            else:
                break
    else:
        scale = 1024 * 1024; capacity = limit_bytes // scale
        items = []
        for it in pool:
            w = math.ceil(it['size'] / scale)
            if w <= capacity: items.append((w, it))
        dp = [0] * (capacity + 1); item_selection = [[] for _ in range(capacity + 1)]
        for weight, original_item in items:
            for w in range(capacity, weight - 1, -1):
                if dp[w - weight] + weight > dp[w]:
                    dp[w] = dp[w - weight] + weight; item_selection[w] = item_selection[w - weight] + [original_item]
        res_list = item_selection[capacity]; total = sum(it['size'] for it in res_list)
        selected_ids = {id(it) for it in res_list}
        remaining_items = sorted([it for it in pool if id(it) not in selected_ids], key=lambda x: x['size'], reverse=True)
        for it in remaining_items:
            if total + it['size'] <= limit_bytes: res_list.append(it); total += it['size']
    return [it['idx'] for it in res_list], total

MIB = 1024 * 1024
rng = random.Random(20261125)
cases = []

def add(sizes, limit, sequential):
    picked, total = python_select(sizes, limit, sequential)
    cases.append({"sizes": sizes, "limit": limit, "sequential": sequential, "picked": picked, "total": total})

# Các ca viết tay (hòa điểm, làm tròn, rỗng, quá nhỏ)
add([], 10 * MIB, False); add([], 10 * MIB, True)
add([4 * MIB, 5 * MIB, 3 * MIB, 3 * MIB], 9 * MIB, True)
add([6 * MIB, 5 * MIB, 3 * MIB, 4 * MIB], 9 * MIB, True)
add([6 * MIB, 5 * MIB, 3 * MIB, 4 * MIB], 9 * MIB, False)
add([3 * MIB, 4 * MIB, 2 * MIB, 5 * MIB], 7 * MIB, False)
add([MIB // 2] * 3, 2 * MIB, False)
add([10 * MIB], 5 * MIB, False)
add([1000], 2000, False)
add([MIB, MIB, MIB, MIB], 2 * MIB, False)

for _ in range(300):
    n = rng.randint(0, 14)
    kind = rng.choice(["mib", "frac", "mixed", "equal"])
    sizes = []
    for _ in range(n):
        if kind == "mib":
            sizes.append(rng.randint(1, 12) * MIB)
        elif kind == "frac":
            sizes.append(rng.randint(1, 12 * MIB))
        elif kind == "equal":
            sizes.append(3 * MIB)
        else:
            sizes.append(rng.choice([rng.randint(1, 900), rng.randint(1, 20) * MIB, rng.randint(1, 20 * MIB)]))
    limit = rng.choice([rng.randint(1, 40) * MIB, rng.randint(1, 40 * MIB), rng.randint(1, 60) * MIB + rng.randint(0, MIB - 1)])
    add(sizes, limit, rng.random() < 0.25)

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "space_vectors.json")
json.dump(cases, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases;", sum(1 for c in cases if not c["sequential"]), "knapsack;",
      sum(1 for c in cases if not c["sequential"] and len(c["picked"]) > 0), "non-empty")
