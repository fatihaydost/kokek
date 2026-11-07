import java.nio.file.*;
import java.util.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.core.turkish.PrimaryPos;

// TrMorphTester'dan Zemberek'in türetmesiz isim çekimi olarak birebir çözdüğü satırları çıkarır.
// Çıktı: kelime \t sözlük_kökü \t ek+ek \t morfem_dizisi
public class Subset {
  static final Locale TR = Locale.forLanguageTag("tr");
  public static void main(String[] a) throws Exception {
    TurkishMorphology m = TurkishMorphology.createWithDefaults();
    List<String> out = new ArrayList<>();
    Map<String,Integer> morphs = new TreeMap<>();
    for (String line : Files.readAllLines(Path.of(a[0]))) {
      String[] f = line.split("\t"); if (f.length < 3) continue;
      List<String> gold = Arrays.asList(f[2].split("\\+"));
      for (SingleAnalysis s : m.analyze(f[0])) {
        if (s.isUnknown() || s.getGroups().length != 1) continue;
        if (s.getDictionaryItem().primaryPos != PrimaryPos.Noun) continue;
        List<SingleAnalysis.MorphemeData> md = s.getMorphemeDataList();
        List<String> suf = new ArrayList<>(); List<String> ids = new ArrayList<>();
        for (int i = 1; i < md.size(); i++) if (!md.get(i).surface.isEmpty()) { suf.add(md.get(i).surface.toLowerCase(TR)); ids.add(md.get(i).morpheme.id); }
        if (!suf.equals(gold)) continue;
        String root = s.getDictionaryItem().root.toLowerCase(TR);
        out.add(f[0] + "\t" + root + "\t" + String.join("+", suf) + "\t" + String.join("+", ids) + "\t" + s.getDictionaryItem().secondaryPos);
        morphs.merge(String.join("+", ids), 1, Integer::sum);
        break;
      }
    }
    Files.write(Path.of(a[1]), out);
    System.out.println("satır=" + out.size());
    morphs.entrySet().stream().sorted((x,y)->y.getValue()-x.getValue()).limit(40).forEach(e -> System.out.println(e.getValue() + "\t" + e.getKey()));
  }
}
