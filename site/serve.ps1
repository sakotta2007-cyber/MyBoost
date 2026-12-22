param(
    [int]$Port = 8080,
    [switch]$NoBrowser
)

# Локальный статический сервер для сайта MyBoost (без Python/Node и без прав администратора).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Collections.Generic;

public static class MbStaticServer
{
    static string root;
    static readonly Dictionary<string, string> Mime = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
    {
        { ".html", "text/html; charset=utf-8" },
        { ".css", "text/css; charset=utf-8" },
        { ".js", "application/javascript; charset=utf-8" },
        { ".json", "application/json; charset=utf-8" },
        { ".png", "image/png" },
        { ".jpg", "image/jpeg" },
        { ".jpeg", "image/jpeg" },
        { ".svg", "image/svg+xml" },
        { ".ico", "image/x-icon" },
        { ".webp", "image/webp" },
        { ".txt", "text/plain; charset=utf-8" },
        { ".md", "text/plain; charset=utf-8" }
    };

    public static void Run(string rootDir, int port)
    {
        root = Path.GetFullPath(rootDir);
        var listener = new TcpListener(IPAddress.Loopback, port);
        listener.Start();
        while (true)
        {
            TcpClient client = listener.AcceptTcpClient();
            ThreadPool.QueueUserWorkItem(state => Handle((TcpClient)state), client);
        }
    }

    static void Handle(TcpClient client)
    {
        try
        {
            client.ReceiveTimeout = 5000;
            client.SendTimeout = 5000;
            using (client)
            using (NetworkStream stream = client.GetStream())
            {
                var reader = new StreamReader(stream, Encoding.ASCII, false, 4096, true);
                string requestLine = reader.ReadLine();
                if (string.IsNullOrEmpty(requestLine)) return;
                string header;
                while (!string.IsNullOrEmpty(header = reader.ReadLine())) { }

                string[] parts = requestLine.Split(' ');
                if (parts.Length < 2) return;
                string method = parts[0];
                string target = parts[1];
                int q = target.IndexOf('?');
                if (q >= 0) target = target.Substring(0, q);

                string path = Uri.UnescapeDataString(target);
                if (path.Length == 0 || path == "/") path = "/index.html";
                if (path.EndsWith("/")) path += "index.html";

                string rel = path.TrimStart('/').Replace('/', Path.DirectorySeparatorChar);
                string full = Path.GetFullPath(Path.Combine(root, rel));
                string rootPrefix = root.TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
                bool found = full.StartsWith(rootPrefix, StringComparison.OrdinalIgnoreCase) && File.Exists(full);

                byte[] body;
                string contentType;
                string status;
                if (found)
                {
                    body = File.ReadAllBytes(full);
                    status = "200 OK";
                    string ext = Path.GetExtension(full);
                    if (!Mime.TryGetValue(ext, out contentType)) contentType = "application/octet-stream";
                }
                else
                {
                    body = Encoding.UTF8.GetBytes("404 Not Found");
                    contentType = "text/plain; charset=utf-8";
                    status = "404 Not Found";
                }

                var sb = new StringBuilder();
                sb.Append("HTTP/1.1 ").Append(status).Append("\r\n");
                sb.Append("Content-Type: ").Append(contentType).Append("\r\n");
                sb.Append("Content-Length: ").Append(body.Length).Append("\r\n");
                sb.Append("Cache-Control: no-cache\r\n");
                sb.Append("X-Content-Type-Options: nosniff\r\n");
                sb.Append("Connection: close\r\n\r\n");

                byte[] head = Encoding.ASCII.GetBytes(sb.ToString());
                stream.Write(head, 0, head.Length);
                if (method != "HEAD") stream.Write(body, 0, body.Length);
                stream.Flush();
            }
        }
        catch { }
    }
}
"@

$url = "http://localhost:$Port/"
Write-Host "MyBoost site: $url"
Write-Host "Folder:      $root"
Write-Host "Press Ctrl+C to stop."
if (-not $NoBrowser) {
    try { Start-Process $url } catch { }
}

try {
    [MbStaticServer]::Run($root, $Port)
} catch {
    $msg = $_.Exception.Message
    if ($_.Exception.InnerException) { $msg = $_.Exception.InnerException.Message }
    Write-Host "Не удалось запустить сервер на порту $Port : $msg"
    Write-Host "Попробуйте другой порт: serve.cmd -Port 8090"
    exit 1
}
