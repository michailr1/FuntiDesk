import '../../lib/funti/file_rules.dart';

void main() {
  for (final ext in ['JPG', 'jpeg', 'png', 'gif', 'bmp', 'webp']) {
    if (!funtiCanPreview('фото.$ext', funtiThumbMaxFileSize)) {
      throw StateError(ext);
    }
  }
  for (final (name, size) in [
    ('a.jpg.exe', 42), ('x', 1), ('a.gif', 0), ('x.svg', 3),
    ('x.png', funtiThumbMaxFileSize + 1)
  ]) {
    if (funtiCanPreview(name, size)) throw StateError(name);
  }
}
