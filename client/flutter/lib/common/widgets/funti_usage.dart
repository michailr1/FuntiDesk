import 'package:flutter/material.dart';

import '../../common.dart';
import '../../funti/file_rules.dart';
import '../../models/file_model.dart';

Future<void> showFuntiUsage(FileController controller, List<Entry> items,
    OverlayDialogManager dm, bool Function() active) async {
  if (items.isEmpty || !active()) return;
  var cancelled = false;
  final tag = dm.showLoading(translate('funti-ft-size-counting'),
      onCancel: () => cancelled = true);
  final usage = FuntiUsage(controller.options.value.isWindows);
  final showHidden = controller.options.value.showHidden;
  try {
    for (final item in items) {
      if (cancelled || !active()) return;
      if (item.isFile) {
        usage.add(item.name, item.size);
        continue;
      }
      final fd = await controller.fileFetcher.fetchDirectoryRecursiveToRemove(
          JobController.jobID.next(), item.path, controller.isLocal, showHidden,
          timeout: const Duration(seconds: 60));
      for (final e in fd.entries) {
        if (!e.isFile) continue;
        usage.add(items.length == 1 ? e.name : '${item.name}/', e.size);
      }
    }
  } catch (e) {
    if (!cancelled && active()) showToast(translate('funti-ft-size-failed'));
    return;
  } finally {
    dm.dismissByTag(tag);
  }
  if (cancelled || !active()) return;
  final rows = usage.largest();
  final name = items.length == 1
      ? items.first.name
      : translate('funti-ft-selected').replaceAll('{}', '${items.length}');
  dm.show((setState, close, context) {
    return CustomAlertDialog(
      title: Text(name, maxLines: 2, overflow: TextOverflow.ellipsis),
      content: SizedBox(
        width: 400,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(translate('funti-ft-size-result')
                .replaceAll('{size}', readableFileSize(usage.total.toDouble()))
                .replaceAll('{files}', '${usage.files}')),
            if (items.length > 1 || !items.first.isFile) ...[
              const SizedBox(height: 12),
              if (rows.isNotEmpty) Text(translate('funti-ft-largest')),
              for (final row in rows)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 5),
                  child: Column(children: [
                    Row(children: [
                      Expanded(
                          child: Tooltip(
                        message: row.key,
                        child: Text(row.key,
                            maxLines: 1, overflow: TextOverflow.ellipsis),
                      )),
                      const SizedBox(width: 8),
                      Text(readableFileSize(row.value.toDouble())),
                    ]),
                    const SizedBox(height: 3),
                    LinearProgressIndicator(
                        value: usage.total > 0 ? row.value / usage.total : 0),
                  ]),
                ),
              Text(translate('funti-ft-usage-note'),
                  style: Theme.of(context).textTheme.bodySmall),
            ],
          ],
        ),
      ),
      actions: [dialogButton('OK', onPressed: close)],
      onSubmit: close,
      onCancel: close,
    );
  });
}
