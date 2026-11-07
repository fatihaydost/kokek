import java.nio.file.*;
import java.util.*;
import zemberek.core.turkish.PrimaryPos;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.generator.WordGenerator;
import zemberek.morphology.lexicon.DictionaryItem;

// Fiil çekimi aday kelimeleri: Zemberek'in kelime üreticisiyle kök × çatı × olumsuzluk × zaman ×
// ikinci zaman × kişi × -DIr. Çıktı tekil yüzey biçimleri, bir satıra bir kelime.
// Kullanım: java Uret.java <kök sayısı> <tohum> <çıktı>
public class Uret {
  public static void main(String[] a) throws Exception {
    TurkishMorphology m = TurkishMorphology.createWithDefaults();
    WordGenerator gen = m.getWordGenerator();
    List<DictionaryItem> fiiller = new ArrayList<>();
    for (DictionaryItem i : m.getLexicon().getAllItems())
      if (i.primaryPos == PrimaryPos.Verb) fiiller.add(i);
    fiiller.sort(Comparator.comparing(i -> i.id));
    Collections.shuffle(fiiller, new Random(Long.parseLong(a[1])));
    List<DictionaryItem> secilen = new ArrayList<>(fiiller.subList(0, Integer.parseInt(a[0])));
    for (String id : new String[] {"demek_Verb", "yemek_Verb", "gitmek_Verb", "etmek_Verb", "kavurmak_Verb", "aramak_Verb", "söylemek_Verb"}) {
      DictionaryItem i = m.getLexicon().getItemById(id);
      if (i != null) secilen.add(i);
    }
    String[][] cati = {{}, {"Caus"}, {"Pass"}, {"Caus", "Pass"}, {"Able"}, {"Caus", "Caus"}, {"Pass", "Able"}};
    String[][] olum = {{}, {"Neg"}, {"Unable"}};
    String[] zaman = {"Imp", "Prog1", "Prog2", "Aor", "Past", "Narr", "Fut", "Opt", "Desr", "Neces"};
    String[][] zaman2 = {{}, {"Past"}, {"Narr"}, {"Cond"}};
    String[] kisi = {"A1sg", "A2sg", "A3sg", "A1pl", "A2pl", "A3pl"};
    String[][] son = {{}, {"Cop"}};
    TreeSet<String> out = new TreeSet<>();
    for (DictionaryItem it : secilen)
      for (String[] c : cati) for (String[] o : olum) for (String z : zaman) for (String[] z2 : zaman2)
        for (String k : kisi) for (String[] s : son) {
          List<String> seq = new ArrayList<>(Arrays.asList(c));
          seq.addAll(Arrays.asList(o)); seq.add(z); seq.addAll(Arrays.asList(z2)); seq.add(k); seq.addAll(Arrays.asList(s));
          try {
            for (WordGenerator.Result r : gen.generate(it, seq.toArray(new String[0]))) out.add(r.surface);
          } catch (Exception e) { /* geçersiz dizi */ }
        }
    Files.write(Path.of(a[2]), out);
    System.out.println("kelime=" + out.size());
  }
}
