import java.lang.management.*;
import java.nio.file.*;
import java.util.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.morphology.lexicon.*;

// `java -cp "veri/lib/*" kiyas/Zemberek.java aday|cumle|gecikme|tam_analiz girdi [cached] [ignore_diacritics]`: kiyas/src/main.rs ile aynı çıktı.
// Varsayılan önbellek kapalı (`ZEMBEREK_CACHE=1` veya argüman `cached` ile varsayılan Caffeine önbelleği açık);
// `ZEMBEREK_IGNORE_DIACRITICS=1` veya argüman `ignore_diacritics` ile Zemberek'in tek geçişli diyakritik-duyarsız kipi açılır.
// JIT için girdi bir kez ısınma turunda işlenir (önbellek açıksa ölçüm turundan önce dinamik önbellek temizlenir), süre ikinci turdur.
public class Zemberek {
  static String posKanonik(DictionaryItem di) {
    String p = di.primaryPos.shortForm;
    String s = di.secondaryPos.shortForm;
    if ("Pron".equals(p)) {
      if ("Pers".equals(s)) return "Pronoun:Personal";
      if ("Demons".equals(s)) return "Pronoun:Demonstrative";
      if ("Ques".equals(s)) return "Pronoun:Question";
      if ("Reflex".equals(s)) return "Pronoun:Reflexive";
      if ("Quant".equals(s)) return "Pronoun:Quantifier";
      return "Pronoun:Other";
    }
    if (("Noun".equals(p) && "Prop".equals(s)) || "Prop".equals(p)) return "ProperNoun";
    if (("Noun".equals(p) && ("Abbrv".equals(s) || "RegAbbrv".equals(s))) || "Abbrv".equals(p)) return "Abbreviation";
    if ("Noun".equals(p)) return "Noun";
    if ("Verb".equals(p)) return "Verb";
    if ("Adj".equals(p)) return "Adjective";
    if ("Adv".equals(p)) return "Adverb";
    if ("Det".equals(p)) return "Determiner";
    if ("Conj".equals(p)) return "Conjunction";
    if ("Postp".equals(p)) return "Postposition";
    if ("Num".equals(p)) return "Numeral";
    if ("Ques".equals(p)) return "Question";
    if ("Interj".equals(p)) return "Interjection";
    if ("Dup".equals(p)) return "Duplicator";
    return p;
  }

  static String analizBicimle(SingleAnalysis x) {
    if (x == null || x.isUnknown()) return "";
    DictionaryItem di = x.getDictionaryItem();
    StringBuilder sb = new StringBuilder();
    sb.append(di.root).append('|').append(posKanonik(di)).append('|');
    List<SingleAnalysis.MorphemeData> md = x.getMorphemeDataList();
    boolean ilk = true;
    for (int i = 1; i < md.size(); i++) {
      SingleAnalysis.MorphemeData d = md.get(i);
      if (d.surface != null && !d.surface.isEmpty()) {
        if (!ilk) sb.append('+');
        sb.append(d.morpheme.id);
        ilk = false;
      }
    }
    return sb.toString();
  }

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
    if ("tam_analiz".equals(a[0])) {
      StringBuilder tout = new StringBuilder();
      int tn = 0;
      long t1 = System.nanoTime();
      for (String s : satirlar) {
        String[] toklar = s.split(" ");
        tn += toklar.length;
        List<WordAnalysis> wa = new ArrayList<>(toklar.length);
        for (String w : toklar) wa.add(m.analyze(w));
        SentenceAnalysis sa = m.disambiguate(s, wa);
        List<SingleAnalysis> best = sa.bestAnalysis();
        for (int i = 0; i < toklar.length; i++) {
          if (i > 0) tout.append('\t');
          SingleAnalysis sel = (i < best.size()) ? best.get(i) : null;
          tout.append(analizBicimle(sel)).append("##");
          WordAnalysis wAn = wa.get(i);
          boolean ilkAday = true;
          for (SingleAnalysis x : wAn) {
            if (x.isUnknown()) continue;
            if (!ilkAday) tout.append(';');
            tout.append(analizBicimle(x));
            ilkAday = false;
          }
        }
        tout.append('\n');
      }
      long sureT = System.nanoTime() - t1;
      System.out.print(tout);
      System.err.printf(Locale.ROOT, "yukleme_ms=%.0f sure_s=%.3f kelime=%d%n", yukleme, sureT / 1e9, tn);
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
