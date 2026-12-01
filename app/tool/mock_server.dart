import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

class MockWisplyServer {
  MockWisplyServer({this.pairCode = 'TESTCODE', this.token = 'tok-test'});

  final String pairCode;
  final String token;

  HttpServer? _server;
  bool codeUsed = false;
  bool revoked = false;
  final replies = <String, List<String>>{};
  final stops = <String>[];
  final started = <String>[];
  final answers = <String>[];
  final inputs = <String>[];
  final actions = <String>[];
  final asks = <Map<String, dynamic>>[
    {
      'id': 'q1',
      'question': 'Claude will Bash ausführen: cargo test',
      'choices': ['ja', 'nein'],
      'deadline': 9999999999.0,
    },
  ];
  final projects = <Map<String, dynamic>>[
    {'dir': 'E:/Wisply', 'name': 'Wisply', 'recent': true},
    {'dir': 'E:/Lighting', 'name': 'Lighting', 'recent': false},
  ];
  final _streams = <StreamController<List<int>>>[];
  final events = <Map<String, dynamic>>[];
  int _seq = 0;

  final agents = <Map<String, dynamic>>[
    {
      'id': 'a1',
      'name': 'Plugin bauen',
      'dir_short': 'wisply',
      'status': 'running',
      'since': '2026-11-02T10:00:00Z',
      'last_line': 'cargo test laeuft',
      'tokens': 12000,
      'cost_est': 0.42,
    },
    {
      'id': 'a2',
      'name': 'Doku schreiben',
      'dir_short': 'docs',
      'status': 'waiting',
      'since': '2026-11-02T09:30:00Z',
      'last_line': 'Soll ich README oder CHANGELOG zuerst machen?',
      'tokens': 4000,
      'cost_est': 0.1,
    },
    {
      'id': 'a3',
      'name': 'Aufräumen',
      'dir_short': 'tools',
      'status': 'done',
      'since': '2026-11-02T08:00:00Z',
      'last_line': 'Alles erledigt',
      'tokens': 800,
      'cost_est': 0.02,
    },
  ];

  int get port => _server!.port;
  String get url =>
      _server == null ? 'http://mock.local' : 'http://127.0.0.1:$port';
  String get pairLink =>
      'wisply://pair?u=${Uri.encodeComponent(url)}&c=$pairCode';

  Future<void> start({int port = 0}) async {
    _server = await HttpServer.bind(InternetAddress.loopbackIPv4, port);
    _server!.listen(_handle);
  }

  Future<void> stop() async {
    for (final c in List.of(_streams)) {
      await c.close();
    }
    _streams.clear();
    await _server?.close(force: true);
  }

  void emit(String kind, String title, String body, {String? agentId}) {
    final e = {
      'seq': ++_seq,
      'kind': kind,
      'title': title,
      'body': body,
      'agent_id': ?agentId,
    };
    events.add(e);
    for (final c in _streams) {
      c.add(utf8.encode('data: ${jsonEncode(e)}\n\n'));
    }
  }

  void _json(HttpResponse res, int code, Object? body) {
    res.statusCode = code;
    res.headers.contentType = ContentType.json;
    res.write(jsonEncode(body));
    res.close();
  }

  Future<void> _handle(HttpRequest req) async {
    final body = await utf8.decoder.bind(req).join();
    final path = req.uri.path;
    if (req.method == 'GET' &&
        path == '/v1/events' &&
        _authorized(req.headers.value('authorization'))) {
      req.response.headers.contentType = ContentType('text', 'event-stream');
      req.response.bufferOutput = false;
      final since = int.tryParse(req.uri.queryParameters['since'] ?? '') ?? 0;
      await req.response.flush();
      final sub = eventStream(since).listen(req.response.add);
      sub.onDone(() => req.response.close());
      req.response.done.whenComplete(sub.cancel);
      return;
    }
    final res = handle(
      req.method,
      path,
      req.headers.value('authorization'),
      body,
    );
    _json(req.response, res.status, res.body);
  }

  bool _authorized(String? auth) => !revoked && auth == 'Bearer $token';

  ({int status, Object? body}) handle(
    String method,
    String path,
    String? auth,
    String body,
  ) {
    if (method == 'POST' && path == '/v1/pair') {
      final j = jsonDecode(body) as Map;
      if (codeUsed || j['code'] != pairCode) return (status: 401, body: {});
      codeUsed = true;
      return (status: 200, body: {'token': token, 'name': j['device']});
    }
    if (!_authorized(auth)) return (status: 401, body: {});
    if (method == 'GET' && path == '/v1/agents') {
      return (status: 200, body: agents);
    }
    if (method == 'GET' && path == '/v1/projects') {
      return (status: 200, body: projects);
    }
    if (method == 'POST' && path == '/v1/agents') {
      final j = jsonDecode(body) as Map;
      if (!projects.any((p) => p['dir'] == j['dir'])) {
        return (status: 403, body: {});
      }
      started.add('${j['dir']} ${j['text']}');
      return (status: 202, body: {});
    }
    if (method == 'GET' && path == '/v1/asks') {
      return (status: 200, body: asks);
    }
    final q = RegExp(r'^/v1/asks/([^/]+)/answer$').firstMatch(path);
    if (method == 'POST' && q != null) {
      final id = q.group(1)!;
      if (!asks.any((a) => a['id'] == id)) return (status: 404, body: {});
      asks.removeWhere((a) => a['id'] == id);
      answers.add('$id ${(jsonDecode(body) as Map)['answer']}');
      return (status: 200, body: {});
    }
    if (method == 'GET' && path == '/v1/screen') {
      return (
        status: 200,
        body: {
          'jpeg': 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
          'w': 16,
          'h': 9,
        },
      );
    }
    if (method == 'POST' && path == '/v1/input') {
      final j = jsonDecode(body) as Map;
      inputs.add(
        [j['kind'], j['text'] ?? j['combo'] ?? j['button'] ?? ''].join(' '),
      );
      return (status: 202, body: {});
    }
    if (method == 'GET' && path == '/v1/actions') {
      return (
        status: 200,
        body: {
          'actions': ['lock', 'mute', 'shutdown'],
          'risky': ['shutdown'],
          'apps': ['Brave'],
        },
      );
    }
    final act = RegExp(r'^/v1/actions/([^/]+)$').firstMatch(path);
    if (method == 'POST' && act != null) {
      final sure = (jsonDecode(body) as Map)['sure'] == true;
      if (act.group(1) == 'shutdown' && !sure) return (status: 428, body: {});
      actions.add(act.group(1)!);
      return (status: 202, body: {});
    }
    if (method == 'GET' && path == '/v1/pc') {
      return (
        status: 200,
        body: {
          'cpu': 12,
          'ram': {'used_gb': 4.0, 'total_gb': 16.0},
          'gpu': {'name': 'GTX', 'load': 7, 'temp': 42},
          'disks': [
            {'mount': 'C:', 'free_gb': 120, 'total_gb': 500},
          ],
        },
      );
    }
    if (method == 'GET' && path == '/v1/status') {
      return (
        status: 200,
        body: {
          'version': '3.1.0',
          'pc': {'free_gb_c': 21.5, 'game_mode': false},
          'limit': {'hit': false, 'reset_at': null},
        },
      );
    }
    final m = RegExp(r'^/v1/agents/([^/]+)(/reply|/stop)?$').firstMatch(path);
    if (m != null) {
      final id = Uri.decodeComponent(m.group(1)!);
      final agent = agents.where((a) => a['id'] == id).firstOrNull;
      if (agent == null) return (status: 404, body: {});
      final tail = m.group(2);
      if (method == 'GET' && tail == null) {
        return (
          status: 200,
          body: {
            ...agent,
            'tail': [
              for (var i = 1; i <= 30; i++) 'Zeile $i von ${agent['name']}',
            ],
          },
        );
      }
      if (method == 'POST' && tail == '/reply') {
        final j = jsonDecode(body) as Map;
        replies.putIfAbsent(id, () => []).add('${j['text']}');
        return (status: 202, body: {});
      }
      if (method == 'POST' && tail == '/stop') {
        stops.add(id);
        agent['status'] = 'done';
        return (status: 202, body: {});
      }
    }
    return (status: 404, body: {});
  }

  Stream<List<int>> eventStream(int since) {
    late StreamController<List<int>> c;
    c = StreamController<List<int>>(
      onListen: () {
        c.add(utf8.encode(': hello\n\n'));
        for (final e in events.where((e) => (e['seq'] as int) > since)) {
          c.add(utf8.encode('data: ${jsonEncode(e)}\n\n'));
        }
        _streams.add(c);
      },
      onCancel: () => _streams.remove(c),
    );
    return c.stream;
  }

  http.Client client() => MockClient.streaming((request, bodyStream) async {
    final body = await bodyStream.bytesToString();
    final path = request.url.path;
    if (request.method == 'GET' &&
        path == '/v1/events' &&
        _authorized(request.headers['Authorization'])) {
      final since =
          int.tryParse(request.url.queryParameters['since'] ?? '') ?? 0;
      return http.StreamedResponse(eventStream(since), 200);
    }
    final res = handle(
      request.method,
      path,
      request.headers['Authorization'],
      body,
    );
    return http.StreamedResponse(
      Stream.value(utf8.encode(jsonEncode(res.body))),
      res.status,
      headers: {'content-type': 'application/json'},
    );
  });
}

Future<void> main(List<String> args) async {
  final port = args.isNotEmpty ? int.parse(args[0]) : 47841;
  final server = MockWisplyServer();
  await server.start(port: port);
  stdout.writeln('mock on ${server.url}');
  stdout.writeln('pair link: ${server.pairLink}');
  Timer.periodic(const Duration(seconds: 20), (_) {
    server.emit(
      'waiting',
      'Agent wartet',
      'Doku schreiben braucht eine Antwort',
      agentId: 'a2',
    );
  });
  await ProcessSignal.sigint.watch().first;
  await server.stop();
}
