import java.io.ByteArrayOutputStream;
import java.lang.classfile.Annotation;
import java.lang.classfile.Attributes;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.FieldModel;
import java.lang.classfile.MethodModel;
import java.lang.classfile.attribute.InnerClassInfo;
import java.lang.constant.ConstantDesc;
import java.net.URI;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileSystems;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.jar.JarFile;
import java.util.zip.Deflater;

public class Classes {
  static final int VISIBLE = 5;
  static final int PRIVATE = 2;
  static final int SYNTHETIC = 0x1000;
  static final int SUPER = 0x20;

  record Entry(ClassModel model, boolean library, boolean open) {}

  static final Map<String, Entry> all = new TreeMap<>();

  public static void main(String[] args) throws Exception {
    Path out = Path.of(args[0]);
    Set<String> extra = new HashSet<>(Files.readAllLines(Path.of(args[1])));
    Set<String> libraries = new HashSet<>(Files.readAllLines(Path.of(args[2])));
    readRuntime();
    for (String jar : List.of(args).subList(3, args.length)) {
      readJar(jar, libraries);
    }
    Set<String> kept = closure(extra);
    Map<String, StringBuilder> packages = new TreeMap<>();
    for (String name : kept) {
      int slash = name.lastIndexOf('/');
      String owner = slash < 0 ? "" : name.substring(0, slash);
      write(packages.computeIfAbsent(owner, x -> new StringBuilder()), name, all.get(name));
    }
    pack(out, packages);
    System.err.println(
        all.size() + " read, " + kept.size() + " kept, " + packages.size() + " packages");
  }

  static void readRuntime() throws Exception {
    var modules = FileSystems.getFileSystem(URI.create("jrt:/")).getPath("/modules");
    Set<String> exported = new HashSet<>();
    for (var module : ModuleLayer.boot().modules()) {
      for (var export : module.getDescriptor().exports()) {
        if (!export.isQualified()) {
          exported.add(export.source().replace('.', '/'));
        }
      }
    }
    try (var files = Files.walk(modules)) {
      for (Path file :
          (Iterable<Path>) files.filter(x -> x.toString().endsWith(".class"))::iterator) {
        if (!file.toString().endsWith("-info.class")) {
          var model = ClassFile.of().parse(Files.readAllBytes(file));
          String name = model.thisClass().asInternalName();
          int slash = name.lastIndexOf('/');
          boolean open = slash > 0 && exported.contains(name.substring(0, slash));
          all.put(name, new Entry(model, false, open));
        }
      }
    }
  }

  static void readJar(String path, Set<String> libraries) throws Exception {
    boolean library =
        libraries.stream()
            .anyMatch(x -> Path.of(path).getFileName().toString().startsWith(x + "-"));
    try (var jar = new JarFile(path)) {
      for (var entry : Collections.list(jar.entries())) {
        String name = entry.getName();
        if (name.endsWith(".class")
            && !name.startsWith("META-INF")
            && !name.endsWith("-info.class")) {
          var model = ClassFile.of().parse(jar.getInputStream(entry).readAllBytes());
          all.putIfAbsent(model.thisClass().asInternalName(), new Entry(model, library, library));
        }
      }
    }
  }

  static Set<String> closure(Set<String> extra) {
    Deque<String> todo = new ArrayDeque<>();
    for (var entry : all.entrySet()) {
      boolean asked = extra.contains(entry.getKey()) && named(entry.getValue().model);
      if (asked || entry.getValue().open && visible(entry.getKey())) {
        todo.add(entry.getKey());
      }
    }
    Set<String> kept = new TreeSet<>();
    while (!todo.isEmpty()) {
      String name = todo.pop();
      if (!all.containsKey(name) || !kept.add(name)) {
        continue;
      }
      var model = all.get(name).model;
      model.superclass().ifPresent(x -> todo.add(x.asInternalName()));
      model.interfaces().forEach(x -> todo.add(x.asInternalName()));
      var info = inner(model);
      if (info != null) {
        info.outerClass().ifPresent(x -> todo.add(x.asInternalName()));
      }
    }
    return kept;
  }

  static boolean visible(String name) {
    var entry = all.get(name);
    if (entry == null) {
      return false;
    }
    var info = inner(entry.model);
    int flags = flags(entry.model);
    if ((flags & SYNTHETIC) != 0
        || (flags & (entry.library ? VISIBLE | PRIVATE : VISIBLE)) == PRIVATE) {
      return false;
    }
    if (!entry.library && (flags & VISIBLE) == 0) {
      return false;
    }
    if (entry.model.findAttribute(Attributes.enclosingMethod()).isPresent()) {
      return false;
    }
    return info == null
        || info.outerClass().isPresent() && visible(info.outerClass().get().asInternalName());
  }

  static boolean named(ClassModel model) {
    boolean local = model.findAttribute(Attributes.enclosingMethod()).isPresent();
    return !local && (flags(model) & SYNTHETIC) == 0;
  }

  static InnerClassInfo inner(ClassModel model) {
    String name = model.thisClass().asInternalName();
    for (var attribute : model.findAttribute(Attributes.innerClasses()).stream().toList()) {
      for (var info : attribute.classes()) {
        if (info.innerClass().asInternalName().equals(name)) {
          return info;
        }
      }
    }
    return null;
  }

  static int flags(ClassModel model) {
    int flags = model.flags().flagsMask() & ~SUPER;
    var info = inner(model);
    return info == null ? flags : flags & ~7 | info.flagsMask();
  }

  static String nested(ClassModel model) {
    var info = inner(model);
    if (info == null || info.outerClass().isEmpty()) {
      String name = model.thisClass().asInternalName();
      return name.substring(name.lastIndexOf('/') + 1);
    }
    var outer = all.get(info.outerClass().get().asInternalName());
    String simple = info.innerName().map(x -> x.stringValue()).orElse("");
    return outer == null ? simple : nested(outer.model) + "." + simple;
  }

  static void write(StringBuilder to, String name, Entry entry) {
    var model = entry.model;
    String signature =
        model
            .findAttribute(Attributes.signature())
            .map(x -> x.signature().stringValue())
            .orElse(null);
    if (signature == null) {
      signature = model.superclass().map(x -> "L" + x.asInternalName() + ";").orElse("");
      for (var x : model.interfaces()) {
        signature += "L" + x.asInternalName() + ";";
      }
    }
    line(to, 'C', nested(model), flags(model), signature);
    annotations(
        to,
        model
            .findAttribute(Attributes.runtimeVisibleAnnotations())
            .map(x -> x.annotations())
            .orElse(List.of()));
    annotations(
        to,
        model
            .findAttribute(Attributes.runtimeInvisibleAnnotations())
            .map(x -> x.annotations())
            .orElse(List.of()));
    for (var x :
        model
            .findAttribute(Attributes.permittedSubclasses())
            .map(x -> x.permittedSubclasses())
            .orElse(List.of())) {
      to.append(" !").append(x.asInternalName());
    }
    to.append('\n');
    for (var x :
        model.findAttribute(Attributes.record()).map(x -> x.components()).orElse(List.of())) {
      to.append('R').append(x.name().stringValue()).append('\n');
    }
    for (var field : model.fields()) {
      int flags = field.flags().flagsMask();
      if (kept(entry, flags)) {
        line(to, 'F', field.fieldName().stringValue(), flags, type(field));
        field
            .findAttribute(Attributes.constantValue())
            .ifPresent(x -> constant(to, x.constant().constantValue()));
        to.append('\n');
      }
    }
    for (var method : model.methods()) {
      int flags = method.flags().flagsMask();
      if (kept(entry, flags) && !method.methodName().equalsString("<clinit>")) {
        line(to, 'M', method.methodName().stringValue(), flags, type(model, method));
        annotations(
            to,
            method
                .findAttribute(Attributes.runtimeVisibleAnnotations())
                .map(x -> x.annotations())
                .orElse(List.of()));
        annotations(
            to,
            method
                .findAttribute(Attributes.runtimeInvisibleAnnotations())
                .map(x -> x.annotations())
                .orElse(List.of()));
        to.append('\n');
      }
    }
  }

  static boolean kept(Entry entry, int flags) {
    return (flags & (SYNTHETIC | PRIVATE)) == 0 && (entry.library || (flags & VISIBLE) != 0);
  }

  static void line(StringBuilder to, char kind, String name, int flags, String type) {
    to.append(kind)
        .append(name)
        .append(' ')
        .append(Integer.toHexString(flags))
        .append(' ')
        .append(type);
  }

  static void annotations(StringBuilder to, List<Annotation> list) {
    for (var x : list) {
      String name = x.className().stringValue();
      to.append(" @").append(name, 1, name.length() - 1);
    }
  }

  static void constant(StringBuilder to, ConstantDesc value) {
    String text = value.toString().replace("\\", "\\\\").replace("\n", "\\n").replace("\r", "\\r");
    to.append(" =").append(text);
  }

  static String type(FieldModel field) {
    return field
        .findAttribute(Attributes.signature())
        .map(x -> x.signature().stringValue())
        .orElse(field.fieldType().stringValue());
  }

  static String type(ClassModel owner, MethodModel method) {
    String generic =
        method
            .findAttribute(Attributes.signature())
            .map(x -> x.signature().stringValue())
            .orElse(null);
    String type = generic != null ? generic : method.methodType().stringValue();
    var info = inner(owner);
    if (generic == null
        && method.methodName().equalsString("<init>")
        && info != null
        && (info.flagsMask() & 8) == 0) {
      type = "(" + type.substring(type.indexOf(';') + 1);
    }
    if (type.indexOf('^') < 0) {
      for (var x :
          method
              .findAttribute(Attributes.exceptions())
              .map(x -> x.exceptions())
              .orElse(List.of())) {
        type += "^L" + x.asInternalName() + ";";
      }
    }
    return type;
  }

  static byte[] deflate(byte[] data) {
    var deflater = new Deflater(9);
    deflater.setInput(data);
    deflater.finish();
    var bytes = new ByteArrayOutputStream();
    var buffer = new byte[1 << 16];
    while (!deflater.finished()) {
      bytes.write(buffer, 0, deflater.deflate(buffer));
    }
    return bytes.toByteArray();
  }

  static void pack(Path out, Map<String, StringBuilder> packages) throws Exception {
    var index = new StringBuilder();
    List<byte[]> chunks = new ArrayList<>();
    long raw = 0;
    for (var entry : packages.entrySet()) {
      byte[] text = entry.getValue().toString().getBytes(StandardCharsets.UTF_8);
      byte[] chunk = deflate(text);
      raw += text.length;
      chunks.add(chunk);
      index
          .append(entry.getKey())
          .append(' ')
          .append(chunk.length)
          .append(' ')
          .append(text.length)
          .append('\n');
    }
    byte[] head = deflate(index.toString().getBytes(StandardCharsets.UTF_8));
    var bytes = new ByteArrayOutputStream();
    bytes.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(head.length).array());
    bytes.write(head);
    for (byte[] chunk : chunks) {
      bytes.write(chunk);
    }
    Files.write(out, bytes.toByteArray());
    System.err.println(raw + " bytes of text, " + bytes.size() + " packed");
  }
}
