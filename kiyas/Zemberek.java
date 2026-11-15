import java.lang.management.*;
import java.nio.file.*;
import java.util.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.morphology.lexicon.RootLexicon;

// `java -cp "veri/lib/*" kiyas/Zemberek.java aday|cumle|gecikme girdi [cached] [ignore_diacritics]`: kiyas/src/main.rs ile aynı çıktı.
// Varsayılan önbellek kapalı (`ZEMBEREK_CACHE=1` veya argüman `cached` ile varsayılan Caffeine önbelleği açık);
// `ZEMBEREK_IGNORE_DIACRITICS=1` veya argüman `ignore_diacritics` ile Zemberek'in tek geçişli diyakritik-duyarsız kipi açılır.
// JIT için girdi bir kez ısınma turunda işlenir (önbellek açıksa ölçüm turundan önce dinamik önbellek temizlenir), süre ikinci turdur.
public class Zemberek {
  public static void main(String[] a) throws Exception {
    zemberek.core.logging.Log.setError();
    boolean onbellek = "1".equals(System.getenv("ZEMBEREK_CACHE"));
    boolean ignoreDiac = "1".equals(System.getenv("ZEMBEREK_IGNORE_DIACRITICS"));
    for (int i = 2; i < a.length; i++) {
      if ("cached".equals(a[i])) onbellek = true;
      else if ("ignore_diacritics".equals(a[i])) ignoreDiac = true;
    }
    long t0 = System.nanoTime();
    TurkishMorphology.Builder b = TurkishMorphology.builder().setLexicon(RootLexicon.getDefault());
    if (!onbellek) b.disableCache();
    if (ignoreDiac) b.ignoreDiacriticsInAnalysis();
    TurkishMorphology m = b.build();
    m.analyze("ev");
    if (onbellek) m.invalidateCache();
    double yukleme = (System.nanoTime() - t0) / 1e6;
    List<String> satirlar = Files.readAllLines(Path.of(a[1]));
    if ("gecikme".equals(a[0])) {
      ThreadMXBean tb = ManagementFactory.getThreadMXBean();
      // JIT ısınması
      int isinmaSay = 0;
      for (String s : satirlar) {
        int tab = s.indexOf('\t');
        if (tab < 0) continue;
        for (String w : s.substring(tab + 1).split(" ")) {
          if (w.isEmpty()) continue;
          m.analyze(w);
          WordAnalysis wa = m.analyze(w);
          m.disambiguate(w, Collections.singletonList(wa));
          isinmaSay++;
          if (isinmaSay >= 2000) break;
        }
        if (isinmaSay >= 2000) break;
      }
      StringBuilder gout = new StringBuilder();
      for (String s : satirlar) {
        int tab = s.indexOf('\t');
        if (tab < 0) continue;
        String dilim = s.substring(0, tab);
        String body = s.substring(tab + 1).trim();
        String[] kelimeler = body.isEmpty() ? new String[0] : body.split(" ");
        int len = kelimeler.length;
        if (len == 0) continue;
        int tekrar = (len <= 200) ? 7 : 3;
        long enIyiAnalyzeNs = Long.MAX_VALUE;
        for (int r = 0; r < tekrar; r++) {
          if (onbellek) m.invalidateCache();
          long c0 = tb.getCurrentThreadCpuTime();
          for (String w : kelimeler) {
            if (m.analyze(w).analysisCount() < 0) System.err.print("");
          }
          long dt = Math.max(0L, tb.getCurrentThreadCpuTime() - c0);
          if (dt < enIyiAnalyzeNs) enIyiAnalyzeNs = dt;
        }
        long enIyiDisambigNs = Long.MAX_VALUE;
        for (int r = 0; r < tekrar; r++) {
          if (onbellek) m.invalidateCache();
          long c0 = tb.getCurrentThreadCpuTime();
          for (String w : kelimeler) {
            WordAnalysis wa = m.analyze(w);
            SentenceAnalysis sa = m.disambiguate(w, Collections.singletonList(wa));
            if (sa.bestAnalysis().isEmpty()) System.err.print("");
          }
          long dt = Math.max(0L, tb.getCurrentThreadCpuTime() - c0);
          if (dt < enIyiDisambigNs) enIyiDisambigNs = dt;
        }
        double aUs = (enIyiAnalyzeNs / 1e3) / len;
        double dUs = (enIyiDisambigNs / 1e3) / len;
        gout.append(String.format(Locale.ROOT, "%s\t%d\t%.3f\t%.3f%n", dilim, len, aUs, dUs));
      }
      System.out.print(gout);
      System.err.printf(Locale.ROOT, "yukleme_ms=%.0f kip=gecikme ignore_diac=%s%n", yukleme, ignoreDiac);
      return;
    }
    StringBuilder out = null;
    long sure = 0; int n = 0;
    for (int tur = 0; tur < 2; tur++) {
      if (onbellek) m.invalidateCache();
      out = new StringBuilder(); n = 0;
      long t = System.nanoTime();
      for (String s : satirlar) {
        if (a[0].equals("aday")) {
          n++;
          LinkedHashSet<String> r = new LinkedHashSet<>();
          for (SingleAnalysis x : m.analyze(s)) if (!x.isUnknown()) r.add(x.getDictionaryItem().root);
          out.append(s).append('\t').append(String.join(",", r)).append('\n');
        } else {
          String[] toklar = s.split(" ");
          n += toklar.length;
          List<WordAnalysis> wa = new ArrayList<>();
          for (String w : toklar) wa.add(m.analyze(w));
          SentenceAnalysis sa = m.disambiguate(s, wa);
          List<String> r = new ArrayList<>();
          for (SingleAnalysis x : sa.bestAnalysis()) r.add(x.isUnknown() ? "" : x.getDictionaryItem().root);
          out.append(String.join(" ", r)).append('\n');
        }
      }
      sure = System.nanoTime() - t;
    }
    System.out.print(out);
    System.err.printf(Locale.ROOT, "yukleme_ms=%.0f sure_s=%.3f kelime=%d%n", yukleme, sure / 1e9, n);
  }
}
