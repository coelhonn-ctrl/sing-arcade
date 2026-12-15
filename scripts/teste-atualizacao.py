#!/usr/bin/env python3
"""Servidor falso da API do GitHub para testar a atualização sem rede.
Uso: scripts/teste-atualizacao.py PORTA  (e SING_TESTE_API=http://127.0.0.1:PORTA SING_TESTE_SUFIXO=-teste.bin)
Confere que a chave vai na API e NÃO vai no redirecionamento para o arquivo (como no GitHub)."""
import hashlib, http.server, json, sys
PORTA = int(sys.argv[1]); DADO = b"pacote-novo"
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def manda(self, code, body=b"", tipo="application/json", extra=()):
        self.send_response(code)
        for k, v in extra: self.send_header(k, v)
        self.send_header("Content-Type", tipo); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        auth = self.headers.get("Authorization", "")
        if self.path.endswith("/releases/latest"):
            if auth != "Bearer github_pat_TESTE0123456789abcdefghij": return self.manda(401)
            rel = {"tag_name": "v9.9.9", "body": "- Coisa nova", "assets": [
                {"name": "SingArcade-9.9.9-outro.zip", "url": f"http://127.0.0.1:{PORTA}/x", "size": 1},
                {"name": "SingArcade-9.9.9-teste.bin", "url": f"http://127.0.0.1:{PORTA}/assets/1", "size": len(DADO),
                 "digest": "sha256:" + hashlib.sha256(DADO).hexdigest()}]}
            return self.manda(200, json.dumps(rel).encode())
        if "/releases?" in self.path:
            rels = [{"tag_name": "v9.9.9", "body": "Texto\n- Coisa nova"}, {"tag_name": "v0.0.1", "body": "- velha"},
                    {"tag_name": "v9.9.8", "body": "- Correção do meio"}, {"tag_name": "v10.0.0", "body": "- futura", "prerelease": True}]
            return self.manda(200, json.dumps(rels).encode())
        if self.path == "/assets/1":
            if self.headers.get("Accept") != "application/octet-stream" or not auth: return self.manda(415)
            return self.manda(302, extra=[("Location", f"http://localhost:{PORTA}/blob")])
        if self.path == "/blob":
            if auth: return self.manda(400, b"chave vazou no redirecionamento")
            return self.manda(200, DADO, "application/octet-stream")
        self.manda(404)
http.server.ThreadingHTTPServer(("127.0.0.1", PORTA), H).serve_forever()
