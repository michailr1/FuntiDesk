import 'dart:math';

import 'package:flutter/material.dart';

import '../../common.dart';
import '../../funti/zip_reader.dart';
import '../../models/file_model.dart';

void showZipList(OverlayDialogManager dm, FuntiZipReader reader, Entry entry) {
  if (!reader.available(entry.name) || !entry.isFile) return;
  final session = reader.session;
  final offsets = [0];
  Future<FuntiZipPage?> load() =>
      reader.load(session, entry.path, offsets.last);
  var page = load();
  dm.show<void>((update, close, context) {
    final size = MediaQuery.sizeOf(context);
    return CustomAlertDialog(
      title: Text(entry.name, maxLines: 1, overflow: TextOverflow.ellipsis),
      content: SizedBox(
        width: min(480.0, size.width * .78),
        height: min(480.0, size.height * .5),
        child: FutureBuilder<FuntiZipPage?>(
          future: page,
          builder: (_, state) {
            if (state.connectionState != ConnectionState.done) {
              return const Center(child: CircularProgressIndicator());
            }
            final data = state.data;
            if (data == null) {
              return Center(
                  child: Column(mainAxisSize: MainAxisSize.min, children: [
                Text(translate('funti-zip-failed')),
                TextButton(
                    onPressed: () => update(() => page = load()),
                    child: Text(translate('Retry'))),
              ]));
            }
            if (data.total == 0) {
              return Center(child: Text(translate('funti-zip-empty')));
            }
            final end = offsets.last + data.rows.length;
            return Column(children: [
              Expanded(
                  child: ListView.builder(
                key: ValueKey(offsets.last),
                itemCount: data.rows.length,
                itemBuilder: (_, i) {
                  final (name, bytes) = data.rows[i];
                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 6),
                    child: Row(children: [
                      Expanded(child: Text(name)),
                      const SizedBox(width: 8),
                      Text(readableFileSize(bytes.toDouble())),
                    ]),
                  );
                },
              )),
              const Divider(),
              Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
                IconButton(
                    icon: const Icon(Icons.chevron_left),
                    tooltip:
                        MaterialLocalizations.of(context).previousPageTooltip,
                    onPressed: offsets.length == 1
                        ? null
                        : () => update(() {
                              offsets.removeLast();
                              page = load();
                            })),
                Flexible(
                    child: Text('${offsets.last + 1}–$end / ${data.total}')),
                IconButton(
                    icon: const Icon(Icons.chevron_right),
                    tooltip: MaterialLocalizations.of(context).nextPageTooltip,
                    onPressed: end >= data.total
                        ? null
                        : () => update(() {
                              offsets.add(end);
                              page = load();
                            })),
              ]),
            ]);
          },
        ),
      ),
      actions: [dialogButton('Close', onPressed: close)],
      onCancel: close,
      onSubmit: close,
    );
  }, backDismiss: true).whenComplete(() {
    if (session == reader.session) reader.cancel();
  });
}
