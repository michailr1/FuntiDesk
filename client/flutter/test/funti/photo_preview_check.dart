import '../../lib/funti/file_rules.dart';

void main() {
  for (final file in [false, true]) {
    for (final selecting in [false, true]) {
      final result = funtiMobilePreview('a.JPG', 500,
          file: file, selecting: selecting);
      if (result != (file && !selecting) ||
          funtiMobilePreview('a.exe', 500, file: file, selecting: selecting)) {
        throw StateError('mobile preview gesture');
      }
    }
  }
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
