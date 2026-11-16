import java.nio.file.*;
import java.util.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.morphology.lexicon.RootLexicon;

// Soğuk başlangıç (S1) için tek geçişli Zemberek cümle kökü: `kiyas/Zemberek.java cumle` ile aynı çözümleme yolu
// (analyze + disambiguate, bestAnalysis kökü), ama ısınma turu yok ve çıktı tek kez yazılır.
// Varsayılan kip önbellekli (Zemberek'in kendi varsayılanı); `nocache` argümanı önbelleği kapatır.
// Derlenmiş sınıfla çalıştırılır (kaynak dosya başlatıcısının derleme süresi ölçüme girmesin):
//   javac -cp "$Z018/*" -d <sinif_dizini> kiyas/ZemberekSoguk.java
//   java -Xmx2g -cp "<sinif_dizini>:$Z018/*" ZemberekSoguk <cumleler.txt> [nocache]
public class ZemberekSoguk {
  public static void main(String[] a) throws Exception {
    zemberek.core.logging.Log.setError();
    TurkishMorphology.Builder b = TurkishMorphology.builder().setLexicon(RootLexicon.getDefault());
    if (a.length > 1 && "nocache".equals(a[1])) b.disableCache();
    TurkishMorphology m = b.build();
    StringBuilder out = new StringBuilder();
    for (String s : Files.readAllLines(Path.of(a[0]))) {
      List<WordAnalysis> wa = new ArrayList<>();
      for (String w : s.split(" ")) wa.add(m.analyze(w));
      SentenceAnalysis sa = m.disambiguate(s, wa);
      List<String> r = new ArrayList<>();
      for (SingleAnalysis x : sa.bestAnalysis()) r.add(x.isUnknown() ? "" : x.getDictionaryItem().root);
      out.append(String.join(" ", r)).append('\n');
    }
    System.out.print(out);
  }
}
