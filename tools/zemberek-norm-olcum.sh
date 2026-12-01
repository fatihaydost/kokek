#!/usr/bin/env bash
# Canlı Zemberek 0.20.1 ölçüm ve çapraz-doğrulama koşucusu:
#   1) Kilitli 4.000-yazım-hatalı TrMor2018 <DOC> (b%10==9, tohum=20261124) kümesinde:
#      - Zemberek 0.20.1 TurkishSpellChecker (unigram `suggestForWord(word)` + bağlamsal `SmoothLm`)
#      - kokek-core `Analyzer::suggest` (`CacheConfig::Disabled`)
#      -> /tmp/z0201_spell_baseline.json
#   2) #Turki$hTweets (2.000 tweet, Sütun 2 ham girdi) üzerinde `norm_olc --score-preds` çapraz-doğrulaması:
#      - Zemberek 0.20.1 `TurkishSentenceNormalizer` (v2)
#      - Zemberek 0.20.1 `LatticeDeasciifier`
#      - kokek-core `restore_diacritics` (`Flexible` ve `Informal`)
#      -> /tmp/z0201_tweets_check.json
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

DENEY="${DENEY_DIZINI:-$HOME/.cache/kokek-deney}"
ZEMBEREK_DIR="${ZEMBEREK_DIR:-$DENEY/zemberek-0.20.1}"
TWEETS_GOLD="${TWEETS_GOLD:-$DENEY/turkishtweets/data.txt}"
if [ -n "${TRMOR_PATH:-}" ]; then
  TRMOR_FILE="$TRMOR_PATH"
elif [ -f "$REPO_ROOT/veri/trmor/trmor2018.train" ]; then
  TRMOR_FILE="$REPO_ROOT/veri/trmor/trmor2018.train"
else
  GIT_COMMON_DIR="$(git -C "$REPO_ROOT" rev-parse --git-common-dir 2>/dev/null || true)"
  if [ -n "$GIT_COMMON_DIR" ]; then
    SHARED_ROOT="$(cd "$REPO_ROOT" && cd "$GIT_COMMON_DIR/.." && pwd)"
  else
    SHARED_ROOT="$REPO_ROOT"
  fi
  TRMOR_FILE="$SHARED_ROOT/veri/trmor/trmor2018.train"
fi

BENCH_DIR="${BENCH_DIR:-/tmp/zemberek-norm-bench}"
SPELL_JSON_OUT="${SPELL_JSON_OUT:-/tmp/z0201_spell_baseline.json}"
TWEETS_JSON_OUT="${TWEETS_JSON_OUT:-/tmp/z0201_tweets_check.json}"
CPU_CORE="${CPU_CORE:-5}"

for tool in java javac cargo python3; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "HATA: gerekli araç bulunamadı: $tool" >&2
    exit 1
  fi
done

if [ ! -d "$ZEMBEREK_DIR" ]; then
  echo "HATA: Zemberek 0.20.1 JAR dizini bulunamadı: $ZEMBEREK_DIR" >&2
  exit 1
fi
if [ ! -f "$TWEETS_GOLD" ]; then
  echo "HATA: #Turki\$hTweets dosyası bulunamadı: $TWEETS_GOLD" >&2
  exit 1
fi
if [ ! -f "$TRMOR_FILE" ]; then
  echo "HATA: TrMor2018 dosyası bulunamadı: $TRMOR_FILE" >&2
  exit 1
fi

CP=""
for jar in "$ZEMBEREK_DIR"/*.jar; do
  [ -f "$jar" ] || continue
  if [ -z "$CP" ]; then
    CP="$jar"
  else
    CP="${CP}:${jar}"
  fi
done
if [ -z "$CP" ]; then
  echo "HATA: $ZEMBEREK_DIR içinde JAR bulunamadı." >&2
  exit 1
fi

PIN=()
if command -v taskset >/dev/null 2>&1 && taskset -c "$CPU_CORE" true >/dev/null 2>&1; then
  PIN=(taskset -c "$CPU_CORE")
fi

mkdir -p "$BENCH_DIR"

echo "=== [1/5] norm_olc release derlemesi ve kilitli girdi dışa aktarımı ==="
cargo build --release -p kokek-train --features train --bin norm_olc
NORM_OLC="${CARGO_TARGET_DIR:-$REPO_ROOT/target}/release/norm_olc"

TYPOS_TSV="$BENCH_DIR/typos_4000.tsv"
TWEETS_IN="$BENCH_DIR/tweets_input.txt"

"$NORM_OLC" --gen-typos-4000 "$TYPOS_TSV" --trmor "$TRMOR_FILE"
"$NORM_OLC" --dump-tweets-input "$TWEETS_IN" --gold "$TWEETS_GOLD"

echo "=== [2/5] Zemberek 0.20.1 Java ölçüm koşucusu derleniyor ($BENCH_DIR) ==="
cat <<'JAVAEOF' > "$BENCH_DIR/ZemberekNormBench.java"
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import zemberek.lm.compression.SmoothLm;
import zemberek.morphology.TurkishMorphology;
import zemberek.normalization.TurkishSentenceNormalizer;
import zemberek.normalization.TurkishSpellChecker;
import zemberek.normalization.deasciifier.latticedeasciifier.LatticeDeasciifier;
import zemberek.normalization.v2.SpanLatticePerceptronNormalizer;

public class ZemberekNormBench {
    private static final String[] CAT_ORDER = {"diacritic", "edit1", "qkey", "edit2"};

    private static final class Query {
        final String id;
        final String category;
        final String typo;
        final String leftCtx;
        final String rightCtx;

        Query(String id, String category, String typo, String leftCtx, String rightCtx) {
            this.id = id;
            this.category = category;
            this.typo = typo;
            this.leftCtx = leftCtx;
            this.rightCtx = rightCtx;
        }
    }

    private static List<Query> loadTypos(Path path) throws IOException {
        List<String> lines = Files.readAllLines(path, StandardCharsets.UTF_8);
        List<Query> out = new ArrayList<>(Math.max(16, lines.size()));
        for (int i = 0; i < lines.size(); i++) {
            String line = lines.get(i);
            if (line.isEmpty()) continue;
            String[] cols = line.split("\t", -1);
            if (i == 0 && "id".equals(cols[0])) continue;
            String left = cols.length > 4 ? cols[4] : "";
            String right = cols.length > 5 ? cols[5] : "";
            out.add(new Query(cols[0], cols[1], cols[2], left, right));
        }
        return out;
    }

    private static String joinTop5(List<String> cands) {
        if (cands == null || cands.isEmpty()) return "";
        int limit = Math.min(5, cands.size());
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < limit; i++) {
            if (i > 0) sb.append('|');
            String s = cands.get(i).replace('\t', ' ').replace('\n', ' ').replace('\r', ' ');
            sb.append(s);
        }
        return sb.toString();
    }

    private static double[] statsUs(List<Double> values) {
        if (values.isEmpty()) return new double[]{0.0, 0.0, 0.0};
        double[] arr = new double[values.size()];
        double sum = 0.0;
        for (int i = 0; i < values.size(); i++) {
            arr[i] = values.get(i);
            sum += arr[i];
        }
        Arrays.sort(arr);
        double p50 = arr[arr.length / 2];
        double p95 = arr[(arr.length * 95) / 100];
        double mean = sum / arr.length;
        return new double[]{p50, p95, mean};
    }

    private static String latencyJson(Map<String, List<Double>> byCat, List<Double> all) {
        double[] ov = statsUs(all);
        StringBuilder sb = new StringBuilder();
        sb.append("{\n");
        sb.append(String.format(Locale.ROOT,
                "  \"overall\": {\"p50_us\": %.2f, \"p95_us\": %.2f, \"mean_us\": %.2f},\n",
                ov[0], ov[1], ov[2]));
        sb.append("  \"categories\": {\n");
        for (int i = 0; i < CAT_ORDER.length; i++) {
            String cat = CAT_ORDER[i];
            double[] st = statsUs(byCat.getOrDefault(cat, Collections.emptyList()));
            String comma = (i + 1 < CAT_ORDER.length) ? "," : "";
            sb.append(String.format(Locale.ROOT,
                    "    \"%s\": {\"p50_us\": %.2f, \"p95_us\": %.2f, \"mean_us\": %.2f}%s\n",
                    cat, st[0], st[1], st[2], comma));
        }
        sb.append("  }\n");
        sb.append("}\n");
        return sb.toString();
    }

    public static void main(String[] args) throws Exception {
        Path typosPath = Path.of(args[0]);
        Path tweetsPath = Path.of(args[1]);
        Path outDir = Path.of(args[2]);

        long tInit0 = System.nanoTime();
        TurkishMorphology morph = TurkishMorphology.createWithDefaults();
        TurkishSpellChecker spell = new TurkishSpellChecker(morph);
        SmoothLm defaultSmoothLm = SpanLatticePerceptronNormalizer.loadDefaultSmoothLm();
        LatticeDeasciifier deasc = LatticeDeasciifier.createWithDefaults(morph);
        TurkishSentenceNormalizer norm = TurkishSentenceNormalizer.createWithDefaults(morph);
        double initMs = (System.nanoTime() - tInit0) / 1e6;
        System.out.printf(Locale.ROOT,
                "Zemberek 0.20.1 initialized in %.1f ms (defaultSmoothLm order=%d)%n",
                initMs, defaultSmoothLm.getOrder());

        List<Query> queries = loadTypos(typosPath);
        List<String> tweets = Files.readAllLines(tweetsPath, StandardCharsets.UTF_8);

        // Full untimed JVM JIT warmup across all 4,000 queries (both modes) before cache invalidation
        // so HotSpot C2 compilation reaches steady state prior to Pass 1 and Pass 2 timing.
        for (int pass = 0; pass < 2; pass++) {
            for (Query q : queries) {
                spell.suggestForWord(q.typo);
                if (defaultSmoothLm.getOrder() >= 2) {
                    String l = q.leftCtx.isEmpty() ? null : q.leftCtx;
                    String r = q.rightCtx.isEmpty() ? null : q.rightCtx;
                    spell.suggestForWord(q.typo, l, r, defaultSmoothLm);
                }
            }
        }

        // 1) Unigram TurkishSpellChecker.suggestForWord(word)
        morph.invalidateCache();
        System.gc();
        Map<String, List<Double>> uniCatLat = new LinkedHashMap<>();
        List<Double> uniAllLat = new ArrayList<>(queries.size());
        List<String> uniPredLines = new ArrayList<>(queries.size() + 1);
        uniPredLines.add("id\tcandidates");
        for (Query q : queries) {
            long t0 = System.nanoTime();
            List<String> cands = spell.suggestForWord(q.typo);
            double us = (System.nanoTime() - t0) / 1e3;
            uniAllLat.add(us);
            uniCatLat.computeIfAbsent(q.category, k -> new ArrayList<>()).add(us);
            uniPredLines.add(q.id + "\t" + joinTop5(cands));
        }
        Files.write(outDir.resolve("z0201_spell_unigram_preds.tsv"), uniPredLines, StandardCharsets.UTF_8);
        Files.writeString(outDir.resolve("z0201_spell_unigram_lat.json"),
                latencyJson(uniCatLat, uniAllLat), StandardCharsets.UTF_8);

        // 2) Contextual TurkishSpellChecker.suggestForWord(word, left, right, defaultSmoothLm)
        if (defaultSmoothLm.getOrder() >= 2) {
            morph.invalidateCache();
            System.gc();
            Map<String, List<Double>> ctxCatLat = new LinkedHashMap<>();
            List<Double> ctxAllLat = new ArrayList<>(queries.size());
            List<String> ctxPredLines = new ArrayList<>(queries.size() + 1);
            ctxPredLines.add("id\tcandidates");
            for (Query q : queries) {
                String l = q.leftCtx.isEmpty() ? null : q.leftCtx;
                String r = q.rightCtx.isEmpty() ? null : q.rightCtx;
                long t0 = System.nanoTime();
                List<String> cands = spell.suggestForWord(q.typo, l, r, defaultSmoothLm);
                double us = (System.nanoTime() - t0) / 1e3;
                ctxAllLat.add(us);
                ctxCatLat.computeIfAbsent(q.category, k -> new ArrayList<>()).add(us);
                ctxPredLines.add(q.id + "\t" + joinTop5(cands));
            }
            Files.write(outDir.resolve("z0201_spell_ctx_preds.tsv"), ctxPredLines, StandardCharsets.UTF_8);
            Files.writeString(outDir.resolve("z0201_spell_ctx_lat.json"),
                    latencyJson(ctxCatLat, ctxAllLat), StandardCharsets.UTF_8);
        }

        // 3) #Turki$hTweets LatticeDeasciifier & TurkishSentenceNormalizer (warmed right before timing)
        for (int i = 0; i < Math.min(500, tweets.size()); i++) {
            deasc.deasciify(tweets.get(i));
            norm.normalize(tweets.get(i));
        }
        morph.invalidateCache();
        List<String> deascOut = new ArrayList<>(tweets.size());
        long td0 = System.nanoTime();
        for (String t : tweets) {
            deascOut.add(deasc.deasciify(t));
        }
        double deascMs = (System.nanoTime() - td0) / 1e6;
        Files.write(outDir.resolve("z0201_deasc_preds.txt"), deascOut, StandardCharsets.UTF_8);

        List<String> normOut = new ArrayList<>(tweets.size());
        long tn0 = System.nanoTime();
        for (String t : tweets) {
            normOut.add(norm.normalize(t));
        }
        double normMs = (System.nanoTime() - tn0) / 1e6;
        Files.write(outDir.resolve("z0201_norm_preds.txt"), normOut, StandardCharsets.UTF_8);

        Files.writeString(
                outDir.resolve("z0201_meta.json"),
                String.format(Locale.ROOT,
                        "{\"init_ms\": %.2f, \"smooth_lm_order\": %d, \"tweets_deasc_ms\": %.2f, \"tweets_norm_ms\": %.2f}\n",
                        initMs, defaultSmoothLm.getOrder(), deascMs, normMs),
                StandardCharsets.UTF_8);
        System.out.printf(Locale.ROOT,
                "Finished Zemberek 0.20.1 runs: typos=%d, tweets=%d (deasc=%.1f ms, norm=%.1f ms)%n",
                queries.size(), tweets.size(), deascMs, normMs);
    }
}
JAVAEOF

javac -cp "$CP" "$BENCH_DIR/ZemberekNormBench.java"

echo "=== [3/5] Zemberek 0.20.1 canlı koşumu (${PIN[*]:-no-pin}) ==="
"${PIN[@]}" java -cp "${CP}:${BENCH_DIR}" ZemberekNormBench "$TYPOS_TSV" "$TWEETS_IN" "$BENCH_DIR"

echo "=== [4/5] Kilitli norm_olc skorlaması (4.000-typo + #Turki\$hTweets) ==="
"$NORM_OLC" --score-spell-preds "$BENCH_DIR/z0201_spell_unigram_preds.tsv" \
  --typos "$TYPOS_TSV" \
  --label "Zemberek 0.20.1 TurkishSpellChecker (unigram)" \
  --json "$BENCH_DIR/z0201_spell_unigram_scores.json"

if [ -f "$BENCH_DIR/z0201_spell_ctx_preds.tsv" ]; then
  "$NORM_OLC" --score-spell-preds "$BENCH_DIR/z0201_spell_ctx_preds.tsv" \
    --typos "$TYPOS_TSV" \
    --label "Zemberek 0.20.1 TurkishSpellChecker (SmoothLm context)" \
    --json "$BENCH_DIR/z0201_spell_ctx_scores.json"
fi

"${PIN[@]}" "$NORM_OLC" --eval-kokek-core-spell \
  --typos "$TYPOS_TSV" \
  --label "kokek-core::suggest (CacheConfig::Disabled)" \
  --dump-preds "$BENCH_DIR/kokek_core_spell_preds.tsv" \
  --json "$BENCH_DIR/kokek_core_spell_scores.json"

"$NORM_OLC" --score-preds "$BENCH_DIR/z0201_norm_preds.txt" \
  --gold "$TWEETS_GOLD" \
  --label "Zemberek 0.20.1 TurkishSentenceNormalizer (v2)" \
  --json "$BENCH_DIR/z0201_tweets_norm.json"

"$NORM_OLC" --score-preds "$BENCH_DIR/z0201_deasc_preds.txt" \
  --gold "$TWEETS_GOLD" \
  --label "Zemberek 0.20.1 LatticeDeasciifier" \
  --json "$BENCH_DIR/z0201_tweets_deasc.json"

"$NORM_OLC" --eval-kokek-core \
  --gold "$TWEETS_GOLD" \
  --mode flexible \
  --label "kokek-core restore_diacritics (Flexible)" \
  --json "$BENCH_DIR/kokek_core_tweets_flex.json"

"$NORM_OLC" --eval-kokek-core \
  --gold "$TWEETS_GOLD" \
  --mode informal \
  --label "kokek-core restore_diacritics (Informal)" \
  --json "$BENCH_DIR/kokek_core_tweets_informal.json"

echo "=== [5/5] JSON raporları derleniyor ==="
python3 - "$BENCH_DIR" "$SPELL_JSON_OUT" "$TWEETS_JSON_OUT" "$CPU_CORE" <<'PYEOF'
import json, os, sys

bench_dir, spell_out, tweets_out, cpu_core = sys.argv[1:5]

def load_json(name):
    p = os.path.join(bench_dir, name)
    if not os.path.exists(p):
        return None
    with open(p, encoding="utf-8") as f:
        return json.load(f)

def merge_lat(score_obj, lat_obj):
    if score_obj is None or lat_obj is None:
        return score_obj
    merged = json.loads(json.dumps(score_obj))
    merged["overall"].update(lat_obj["overall"])
    for cat, lvals in lat_obj["categories"].items():
        if cat in merged["categories"]:
            merged["categories"][cat].update(lvals)
    return merged

meta = load_json("z0201_meta.json") or {}
spell_bundle = {
    "benchmark": "TrMor2018 <DOC> test (b%10==9) 4000-typo deterministic seed=20261124",
    "pinned_cpu_core": int(cpu_core),
    "zemberek_meta": meta,
    "zemberek_0_20_1_unigram": merge_lat(
        load_json("z0201_spell_unigram_scores.json"),
        load_json("z0201_spell_unigram_lat.json"),
    ),
    "zemberek_0_20_1_contextual": merge_lat(
        load_json("z0201_spell_ctx_scores.json"),
        load_json("z0201_spell_ctx_lat.json"),
    ),
    "kokek_core_suggest": load_json("kokek_core_spell_scores.json"),
}
with open(spell_out, "w", encoding="utf-8") as f:
    json.dump(spell_bundle, f, ensure_ascii=False, indent=2)
    f.write("\n")

tweets_bundle = {
    "benchmark": "#Turki$hTweets 2000-tweet locked §5.4 evaluation (Col 2 raw input)",
    "zemberek_meta": meta,
    "zemberek_0_20_1_normalizer_v2": load_json("z0201_tweets_norm.json"),
    "zemberek_0_20_1_lattice_deasciifier": load_json("z0201_tweets_deasc.json"),
    "kokek_core_flexible": load_json("kokek_core_tweets_flex.json"),
    "kokek_core_informal": load_json("kokek_core_tweets_informal.json"),
}
with open(tweets_out, "w", encoding="utf-8") as f:
    json.dump(tweets_bundle, f, ensure_ascii=False, indent=2)
    f.write("\n")

print(f"Wrote {spell_out}")
print(f"Wrote {tweets_out}")
PYEOF
