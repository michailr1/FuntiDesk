import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../common.dart';
import '../../models/file_model.dart';

DialogBuilder funtiPhotoDialog(
    Entry entry, bool isLocal, FuntiThumbnails thumbs,
    {VoidCallback? onSelect}) {
  // Share the thumbnail queue with the rows. Never call Open or download.
  final remote = isLocal ? null : thumbs.get(entry);
  Widget unavailable() =>
      Center(child: Text(translate('funti-ft-preview-unavailable')));
  Widget failed(BuildContext context, Object error, StackTrace? stack) =>
      unavailable();
  return (setState, close, context) {
    final viewport = MediaQuery.sizeOf(context);
    return CustomAlertDialog(
      title: Text(entry.name, maxLines: 1, overflow: TextOverflow.ellipsis),
      content: SizedBox(
        width: min(460.0, viewport.width * .7),
        height: min(420.0, viewport.height * .5),
        child: remote == null
            ? Image(
                image: ResizeImage(FileImage(File(entry.path)),
                    width: 1024, height: 1024, policy: ResizeImagePolicy.fit),
                fit: BoxFit.contain,
                errorBuilder: failed)
            : FutureBuilder<Uint8List?>(
                future: remote,
                builder: (_, state) {
                  if (state.connectionState != ConnectionState.done) {
                    return const Center(child: CircularProgressIndicator());
                  }
                  final bytes = state.data;
                  if (bytes == null) return unavailable();
                  return Image.memory(bytes,
                      fit: BoxFit.contain, errorBuilder: failed);
                }),
      ),
      actions: [
        if (onSelect != null)
          dialogButton('Select', isOutline: true, onPressed: () {
            close();
            onSelect();
          }),
        dialogButton('Close', onPressed: close),
      ],
      onSubmit: close,
      onCancel: close,
    );
  };
}
