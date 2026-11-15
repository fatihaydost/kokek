import java.nio.file.*;
import java.util.*;
import java.util.stream.*;
import zemberek.tokenization.*;

// `java -cp "veri/lib/*" kiyas/ZemberekBolut.java tok|cumle dosya`: examples/bolut.rs ile aynı çıktı.
public class ZemberekBolut {
  public static void main(String[] a) throws Exception {
    zemberek.core.logging.Log.setError();
    if (a[0].equals("tok")) {
      TurkishTokenizer t = TurkishTokenizer.DEFAULT;
      for (String s : Files.readAllLines(Path.of(a[1])))
        System.out.println(String.join("\t", t.tokenizeToStrings(s)));
    } else {
      String m = Files.readString(Path.of(a[1])).replace("\n", " ");
      for (String c : TurkishSentenceExtractor.DEFAULT.fromParagraph(m)) System.out.println(c);
    }
  }
}
