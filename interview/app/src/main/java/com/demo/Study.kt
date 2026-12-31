package com.demo

import android.content.Context
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.text.Layout
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.text.style.LeadingMarginSpan
import android.text.style.StyleSpan
import android.text.style.TypefaceSpan
import android.view.View
import android.widget.LinearLayout
import androidx.core.widget.NestedScrollView

private const val KOTLIN = "abstract|as|break|by|catch|class|companion|const|constructor|continue|data|do|else|enum|false|finally|for|fun|if|import|in|init|inline|inner|interface|internal|is|lateinit|null|object|open|operator|out|override|package|private|protected|public|return|sealed|super|suspend|tailrec|this|throw|true|try|typealias|val|var|vararg|when|while"
private const val JAVA = "abstract|boolean|break|byte|case|catch|char|class|continue|default|do|double|else|enum|extends|false|final|finally|float|for|if|implements|import|instanceof|int|interface|long|native|new|null|package|private|protected|public|record|return|short|static|super|switch|synchronized|this|throw|throws|transient|true|try|var|void|volatile|while"
const val EXPLAIN = "关键解释"
const val FOCUS = "重点理解"
const val CODE = "完整代码"
private const val MORE = "还用到的代码"

/** 每个案例下面的几段：关键解释、重点理解、完整代码、还用到的代码。讲解在 assets/notes/编号.md，和电脑上文档里的是同一份 */
fun LinearLayout.addStudy(case: Case) {
    val notes = try { context.assets.open("notes/${case.id}.md").bufferedReader().readText().replace("\r\n", "\n") } catch (_: java.io.IOException) { "" }
    addNotes(notes.substringBefore("\n# $MORE\n"))
    addHead(CODE)
    put(context.label("黄色的是关键的几行。" + when {
        case.hasPage -> "代码从 build() 开始执行：buttons 里写的是按钮的名字，点了就执行它后面大括号里的代码；log、good、bad 是往黑色区域写一行字。"
        case.id == "U01" -> "每个写着 @Test 的方法是一条测试。"
        else -> "代码从 main 开始执行，其他的类和方法都由它来调用。"
    }, 13f, C.soft), 4)
    addCode(context.assets.open(case.file).bufferedReader().readText().replace("\r\n", "\n").trim(), case.file.substringAfterLast('.'))
    val more = notes.substringAfter("\n# $MORE\n", "")
    if (more.isNotEmpty()) { addHead(MORE); addNotes(more) }
}

private fun LinearLayout.put(view: View, top: Int) = addView(view, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = top.dp })
private fun LinearLayout.addHead(name: String) = put(context.label(name, 17f, C.text, true).apply { tag = name }, 26)
private fun LinearLayout.addCode(code: String, kind: String) = put(context.label("", 11.5f).apply {
    typeface = Typeface.MONOSPACE
    background = round(Color.WHITE, line = C.line)
    setPadding(10.dp, 10.dp, 10.dp, 14.dp)
    setTextIsSelectable(true)
    breakStrategy = Layout.BREAK_STRATEGY_SIMPLE       // 默认的折行办法遇到很长的一句，右边会被切掉
    // 开头的空格加第一个词就超过一行时，空格换成不能断开的，不然会先空出一行
    val width = resources.displayMetrics.widthPixels - 52.dp
    text = color(Regex("(?m)^ +\\S+").replace(code) { if (paint.measureText(it.value) > width) it.value.replace(' ', '\u00A0') else it.value }, kind, paint)
}, 8)

/** 讲解是简单的 Markdown：# 大标题，## 小标题，三个反引号中间是代码，其他是文字，空一行就是新的一段 */
private fun LinearLayout.addNotes(notes: String) {
    val lines = ArrayList<String>()
    var kind: String? = null        // 正在代码中间时，是哪种代码
    fun flush() { if (lines.isNotEmpty()) put(context.label(rich(lines.joinToString("\n")), 14f, C.text), 8); lines.clear() }
    for (line in notes.split("\n")) when {
        kind != null -> if (line.startsWith("```")) { addCode(lines.joinToString("\n"), kind); lines.clear(); kind = null } else lines += line
        line.startsWith("```") -> { flush(); kind = line.drop(3) }
        line.startsWith("# ") -> { flush(); addHead(line.drop(2)) }
        line.startsWith("## ") -> { flush(); put(context.label(line.drop(3), 15f, C.blue, true), 14) }
        line.isBlank() -> flush()
        else -> lines += line
    }
    flush()
}

/** 页面最上面的三个小标签，点一下跳到那一段 */
fun Context.studyLinks() = LinearLayout(this).apply {
    for (name in arrayOf(EXPLAIN, FOCUS, CODE)) addView(label("$name ↓", 13f, C.blue, true).apply {
        background = round(Color.WHITE, 16, C.line)
        setPadding(12.dp, 6.dp, 12.dp, 6.dp)
        setOnClickListener { it.rootView.jumpTo(name) }
    }, LinearLayout.LayoutParams(WRAP, WRAP).apply { rightMargin = 8.dp })
}

fun View.jumpTo(name: String) {
    val target = findViewWithTag<View>(name) ?: return
    var scroll = target.parent
    while (scroll != null && scroll !is NestedScrollView) scroll = scroll.parent
    val page = scroll as? NestedScrollView ?: return
    fun top() = Rect(0, 0, 1, 1).also { page.offsetDescendantRectToMyCoords(target, it) }.top - 10.dp
    page.smoothScrollTo(0, top())
    page.postDelayed({ if (page.scrollY != top()) page.scrollTo(0, top()) }, 500)     // 滑动时，上面的结果可能还在变长，到了再对准一次
}

/** 讲解里的 **粗体** 和 `代码` */
private fun rich(text: String): CharSequence {
    val out = SpannableStringBuilder()
    for (line in text.split("\n")) {
        if (out.isNotEmpty()) out.append("\n")
        val start = out.length
        val dot = Regex("^\\s*(- |\\d+\\. )").find(line)?.value ?: ""
        var from = 0
        val body = if (dot.trim() == "-") "• " + line.substring(dot.length) else line.trimStart()
        for (match in Regex("\\*\\*(.+?)\\*\\*|`([^`]+)`").findAll(body)) {
            out.append(body, from, match.range.first)
            val at = out.length
            val bold = match.groups[1]
            if (bold != null) { out.append(bold.value.replace("`", "")); out.setSpan(StyleSpan(Typeface.BOLD), at, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
            else {
                out.append(match.groupValues[2])
                out.setSpan(TypefaceSpan("monospace"), at, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                out.setSpan(ForegroundColorSpan(C.blue), at, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
            from = match.range.last + 1
        }
        out.append(body, from, body.length)
        if (dot.isNotEmpty() && out.length > start) out.setSpan(LeadingMarginSpan.Standard(0, 16.dp), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    }
    return out
}

/** 给代码着色。一行放不下时折到下一行，并且往里缩，不用左右滑 */
private fun color(code: String, kind: String, paint: Paint): Spanned {
    val text = SpannableString(code)
    fun mark(span: Any, from: Int, to: Int) = text.setSpan(span, from, to, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    // 五组依次是：注释、文字、关键字、注解、数字
    val parts = Regex(when (kind) {
        "java", "kt", "kotlin", "kts" -> "(/\\*[\\s\\S]*?\\*/|//[^\\n]*)|(\"\"\"[\\s\\S]*?\"\"\"|\"(?:\\\\.|[^\"\\\\\\n])*\")|\\b(${if (kind == "java") JAVA else KOTLIN})\\b|(@\\w+)|\\b(\\d[\\w.]*)"
        "xml" -> "(<!--[\\s\\S]*?-->)|(\"[^\"]*\")|(</?[\\w.-]+|/?>)|([\\w:]+(?==))|\\b(\\d[\\w.]*)"
        else -> "(#[^\\n]*)|(\"[^\"\\n]*\")|((?<!\\S)-\\w+)|(@[\\w.*]+)|\\b(\\d[\\w.]*)"
    })
    val comments = ArrayList<IntRange>()
    for (match in parts.findAll(code)) {
        val color = when {
            match.groups[1] != null -> { comments += match.range; "#15803D" }
            match.groups[2] != null -> "#B45309"
            match.groups[3] != null -> "#7C3AED"
            match.groups[4] != null -> "#0891B2"
            else -> "#2563EB"
        }
        mark(ForegroundColorSpan(Color.parseColor(color)), match.range.first, match.range.last + 1)
    }
    val one = paint.measureText(" ")
    var from = 0
    for (line in code.split("\n")) {
        val end = from + line.length
        if (end > from) mark(LeadingMarginSpan.Standard(0, ((line.length - line.trimStart().length + 4) * one).toInt()), from, minOf(end + 1, code.length))
        val note = comments.firstOrNull { it.first in from until end && code.startsWith("//", it.first) }
        if (note != null && "关键" in code.substring(note.first, end)) {
            // 注释单独占一行时，说的是它下面那一句
            var last = end
            if (note.first - from == line.length - line.trimStart().length) {
                last = code.indexOf('\n', minOf(end + 1, code.length)).let { if (it < 0) code.length else it }
                while (code.substring(code.lastIndexOf('\n', last - 1) + 1, last).trimStart().startsWith("//") && last < code.length) last = code.indexOf('\n', last + 1).let { if (it < 0) code.length else it }
            }
            mark(BackgroundColorSpan(Color.parseColor("#FEF3C7")), from + line.length - line.trimStart().length, last)
        }
        from = end + 1
    }
    return text
}
