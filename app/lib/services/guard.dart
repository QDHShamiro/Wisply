import 'package:local_auth/local_auth.dart';

typedef AskOwner = Future<bool> Function(String reason);

class Guard {
  Guard({AskOwner? ask, this.keep = const Duration(minutes: 10)})
    : _ask = ask ?? _device;

  final AskOwner _ask;
  final Duration keep;
  DateTime? _until;

  static Future<bool> _device(String reason) async {
    try {
      return await LocalAuthentication().authenticate(localizedReason: reason);
    } on Exception {
      return false;
    }
  }

  Future<bool> allow(String reason) async {
    final until = _until;
    if (until != null && DateTime.now().isBefore(until)) return true;
    final ok = await _ask(reason);
    if (ok) _until = DateTime.now().add(keep);
    return ok;
  }
}
