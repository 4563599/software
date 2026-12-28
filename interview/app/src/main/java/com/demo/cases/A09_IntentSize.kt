package com.demo.cases

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import androidx.appcompat.app.AppCompatActivity
import com.demo.*
import java.io.File

/**
 * A09 Intent 能传多大的数据
 * 场景：编辑完一张大图，要传给下一个页面。
 */
class A09_IntentSize : CasePage() {
    override fun build() {
        title("直接放进 Intent")
        // ① 四种大小，都走下面的 send()
        buttons("100 KB" to { send(100) }, "400 KB" to { send(400) }, "1100 KB（报异常）" to { send(1100) }, "800 KB（整个 App 会没了）" to { send(800) })
        text("超过 1MB：发不出去，马上抛异常，还能 catch。\n500KB 到 1MB：最坑！我这边发出去了，不报错；但系统转交给新页面时，用的是只有一半大小的那种通信，装不下。系统试两次都失败，就把整个 App 结束掉。\n所以记住：实际安全的只有 500KB 以内，越小越好。")

        title("传大东西的办法：只传一个“地址”")
        buttons("5 MB 写进文件，传路径" to {
            val file = File(requireContext().cacheDir, "big.bin").apply { writeBytes(ByteArray(5 * 1024 * 1024)) }
            // ② 关键：只传几十个字的路径，对方自己去读文件
            startActivity(Intent(context, SizeActivity::class.java).putExtra("path", file.path))
            good("传的是路径：${file.path.length} 个字")
        }, "放在同一个进程的内存里" to {
            // ③ 同一个进程，直接放在内存里，用完要清掉
            Holder.data = ByteArray(5 * 1024 * 1024)
            startActivity(Intent(context, SizeActivity::class.java))
            good("什么都没传，对方自己去拿")
        })
    }

    private fun send(kb: Int) {
        try {
            startActivity(Intent(context, SizeActivity::class.java).putExtra("data", ByteArray(kb * 1024)))
            good("$kb KB：传过去了")
        } catch (e: RuntimeException) {
            // 真正的原因包在里面：TransactionTooLargeException
            bad("$kb KB：${(e.cause ?: e).javaClass.simpleName}")
        }
    }

    object Holder { var data: ByteArray? = null }
}

class SizeActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val size = intent.getByteArrayExtra("data")?.size ?: intent.getStringExtra("path")?.let { File(it).length().toInt() } ?: A09_IntentSize.Holder.data?.size ?: 0
        A09_IntentSize.Holder.data = null
        setContentView(label("收到 ${size / 1024} KB\n\n点一下返回", 20f).apply { gravity = Gravity.CENTER; setBackgroundColor(Color.WHITE); setOnClickListener { finish() } })
    }
}
