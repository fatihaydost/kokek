import java.nio.file.*;
import java.util.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.morphology.lexicon.RootLexicon;

// `java -cp "veri/lib/*" kiyas/Zemberek.java aday|cumle girdi`: kiyas/src/main.rs ile aynı çıktı.
// Önbellek kapalı; JIT için girdi bir kez ısınma turunda işlenir, süre ikinci turdur.
public class Zemberek {
  public static void main(String[] a) throws Exception {
    long t0 = System.nanoTime();
    TurkishMorphology m = TurkishMorphology.builder()
        .setLexicon(RootLexicon.getDefault()).disableCache().build();
    m.analyze("ev");
    double yukleme = (System.nanoTime() - t0) / 1e6;
    List<String> satirlar = Files.readAllLines(Path.of(a[1]));
    StringBuilder out = null;
    long sure = 0; int n = 0;
    for (int tur = 0; tur < 2; tur++) {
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
