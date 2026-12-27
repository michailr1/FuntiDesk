import 'dart:async';
import 'dart:convert';

bool zipSupported(dynamic additions) {
  if (additions is! String || additions.isEmpty) return false;
  try {
    final data = jsonDecode(additions);
    return data is Map && data['funti_zip_list'] == true;
  } on FormatException {
    return false;
  }
}

class FuntiZipPage {
  final int total;
  final List<(String, int)> rows;
  FuntiZipPage(this.total, this.rows);

  static FuntiZipPage? parse(String page, int offset) {
    if (page.isEmpty || page.length > 131072 || offset < 0) return null;
    try {
      final data = jsonDecode(page);
      if (data case [int count, List entries]) {
        if (count < 0 ||
            count > 10000 ||
            entries.length > 200 ||
            entries.length + offset > count ||
            (count > 0 && entries.isEmpty)) return null;
        final rows = <(String, int)>[];
        for (final item in entries) {
          if (item case [String name, int size]) {
            if (size < 0 ||
                size > 0xffffffff ||
                name.isEmpty ||
                name.length > 4096) return null;
            // Keep each name on its own row and suppress bidi overrides.
            rows.add((
              name.replaceAll(
                  RegExp(r'[\x00-\x1f\x7f-\x9f\u2028-\u202e\u2066-\u2069]'),
                  '�'),
              size
            ));
          } else {
            return null;
          }
        }
        return FuntiZipPage(count, rows);
      }
    } on FormatException {
      return null;
    }
    return null;
  }
}

// One outstanding request per file window. An old reply must never complete
// the next request, even after switching to another computer.
class FuntiZipReader {
  final Future<void> Function(int, String, int) send;
  FuntiZipReader(this.send);
  int _id = 0;
  bool _enabled = false;
  int _session = 0;
  int get session => _session;
  Completer<String>? _waiting;

  void reset({bool enabled = false}) {
    cancel();
    _session++;
    _enabled = enabled;
  }

  bool available(String name) =>
      _enabled && name.toLowerCase().endsWith('.zip');

  void cancel() {
    final pending = _waiting;
    _waiting = null;
    if (pending != null && !pending.isCompleted) pending.complete('');
  }

  void receive(Map<String, dynamic> event) {
    if (event['id']?.toString() != '$_id') return;
    final page = event['page'];
    final pending = _waiting;
    if (pending != null && !pending.isCompleted) {
      pending.complete(page is String ? page : '');
    }
  }

  Future<FuntiZipPage?> load(int session, String path, int offset) async {
    if (session != _session ||
        !available(path) ||
        _waiting != null ||
        offset < 0 ||
        offset >= 10000) return null;
    final pending = _waiting = Completer<String>();
    try {
      await send(++_id, path, offset).timeout(const Duration(seconds: 5));
      final data = await pending.future.timeout(const Duration(seconds: 15));
      if (_waiting == pending) return FuntiZipPage.parse(data, offset);
    } catch (_) {
      // The dialog offers a retry without exposing paths or transport errors.
      return null;
    } finally {
      if (_waiting == pending) _waiting = null;
    }
    return null;
  }
}
