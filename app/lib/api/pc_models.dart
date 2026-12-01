import 'dart:convert';
import 'dart:typed_data';

double? _num(Object? v) => (v as num?)?.toDouble();

class Shot {
  Shot({required this.bytes, required this.width, required this.height});

  final Uint8List bytes;
  final int width;
  final int height;

  factory Shot.fromJson(Map<String, dynamic> j) => Shot(
    bytes: base64Decode('${j['jpeg'] ?? ''}'),
    width: (j['w'] as num?)?.toInt() ?? 16,
    height: (j['h'] as num?)?.toInt() ?? 9,
  );
}

class Drive {
  Drive(this.mount, this.freeGb, this.totalGb);

  final String mount;
  final double freeGb;
  final double totalGb;
}

class PcValues {
  PcValues({
    this.cpu,
    this.ramUsed,
    this.ramTotal,
    this.gpuName,
    this.gpuLoad,
    this.gpuTemp,
    this.drives = const [],
  });

  final double? cpu;
  final double? ramUsed;
  final double? ramTotal;
  final String? gpuName;
  final double? gpuLoad;
  final double? gpuTemp;
  final List<Drive> drives;

  factory PcValues.fromJson(Map<String, dynamic> j) {
    final ram = (j['ram'] as Map?) ?? const {};
    final gpu = (j['gpu'] as Map?) ?? const {};
    return PcValues(
      cpu: _num(j['cpu']),
      ramUsed: _num(ram['used_gb']),
      ramTotal: _num(ram['total_gb']),
      gpuName: gpu['name'] as String?,
      gpuLoad: _num(gpu['load']),
      gpuTemp: _num(gpu['temp']),
      drives: ((j['disks'] as List?) ?? const [])
          .whereType<Map>()
          .map(
            (d) => Drive(
              '${d['mount'] ?? ''}',
              _num(d['free_gb']) ?? 0,
              _num(d['total_gb']) ?? 0,
            ),
          )
          .toList(),
    );
  }
}

class PcActions {
  PcActions({
    this.actions = const [],
    this.risky = const [],
    this.apps = const [],
  });

  final List<String> actions;
  final List<String> risky;
  final List<String> apps;

  static List<String> _list(Object? v) =>
      ((v as List?) ?? const []).map((e) => '$e').toList();

  factory PcActions.fromJson(Map<String, dynamic> j) => PcActions(
    actions: _list(j['actions']),
    risky: _list(j['risky']),
    apps: _list(j['apps']),
  );
}
