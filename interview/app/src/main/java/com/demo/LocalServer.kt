package com.demo

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import java.util.zip.GZIPOutputStream

/** 开在 App 里面的小服务器，只有本机能访问，所以这些案例不用联网 */
object LocalServer {
    val connections = AtomicInteger()       // 一共建立过几个连接
    val requests = AtomicInteger()          // 一共收到几个请求
    @Volatile var lastBytes = 0             // 最近一次返回了多少字节
    private val pool = Executors.newCachedThreadPool()
    private var address = ""

    @Synchronized fun start(): String {
        if (address.isEmpty()) {
            val opened = Executors.newSingleThreadExecutor().submit<ServerSocket> { ServerSocket(0, 50, InetAddress.getByName("127.0.0.1")) }.get()
            pool.execute { while (true) { val client = opened.accept(); pool.execute { try { serve(client) } catch (_: Exception) {} } } }
            address = "http://127.0.0.1:${opened.localPort}"
        }
        return address
    }

    private fun serve(client: Socket) = client.use {
        connections.incrementAndGet()
        client.tcpNoDelay = true
        Thread.sleep(50)                    // 真实网络里，建立连接要来回好几趟，这里用 50 毫秒代替
        val input = client.getInputStream().bufferedReader()
        while (true) {
            val path = (input.readLine() ?: return).split(" ")[1]
            val headers = HashMap<String, String>()
            while (true) { val line = input.readLine() ?: return; if (line.isEmpty()) break; headers[line.substringBefore(':').lowercase()] = line.substringAfter(':').trim() }
            requests.incrementAndGet()
            var status = "200 OK"; var type = "application/json"; var extra = ""
            var body = when {
                path.startsWith("/image") -> { Thread.sleep(300); type = "image/png"; picture }
                path.startsWith("/order") -> if (headers["token"] == "new") "{\"orders\":3}".toByteArray() else { status = "401 Unauthorized"; "{\"error\":\"token 过期\"}".toByteArray() }
                path.startsWith("/small") -> "{\"ok\":true}".toByteArray()
                else -> { Thread.sleep(150); json }
            }
            if ("cache" in path) extra += "Cache-Control: max-age=60\r\n"
            if (headers["accept-encoding"]?.contains("gzip") == true && type != "image/png") { body = zip(body); extra += "Content-Encoding: gzip\r\n" }
            lastBytes = body.size
            val close = headers["connection"].equals("close", true)
            val head = "HTTP/1.1 $status\r\nContent-Type: $type\r\nContent-Length: ${body.size}\r\n$extra${if (close) "Connection: close\r\n" else ""}\r\n"
            client.getOutputStream().apply { write(head.toByteArray() + body); flush() }
            if (close) return
        }
    }

    private val json by lazy { (1..800).joinToString(",", "[", "]") { "{\"id\":$it,\"name\":\"$it 号充电桩\",\"power\":120,\"state\":\"空闲\"}" }.toByteArray() }
    private fun zip(data: ByteArray) = ByteArrayOutputStream().also { out -> GZIPOutputStream(out).use { it.write(data) } }.toByteArray()

    private val picture by lazy { ByteArrayOutputStream().also { photo(900, 600).compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray() }

    /** 画一张像照片的图 */
    fun photo(width: Int, height: Int): Bitmap {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap); val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        val w = width.toFloat(); val h = height.toFloat()
        paint.shader = LinearGradient(0f, 0f, 0f, h * 0.7f, Color.parseColor("#1D4ED8"), Color.parseColor("#FDE68A"), Shader.TileMode.CLAMP)
        canvas.drawRect(0f, 0f, w, h, paint)
        paint.shader = null
        paint.color = Color.parseColor("#FB923C"); canvas.drawCircle(w * 0.72f, h * 0.45f, h * 0.12f, paint)
        for ((i, color) in listOf("#4D7C0F", "#3F6212", "#365314").withIndex()) { paint.color = Color.parseColor(color); canvas.drawOval(w * (i * 0.3f - 0.25f), h * (0.6f + i * 0.08f), w * (i * 0.3f + 0.75f), h * 1.5f, paint) }
        paint.color = Color.WHITE
        val random = java.util.Random(1)
        repeat(1500) { paint.alpha = random.nextInt(90); canvas.drawCircle(random.nextFloat() * w, random.nextFloat() * h, h / 300f * (1 + random.nextInt(3)), paint) }
        return bitmap
    }
}
