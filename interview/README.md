# 开发案例

137 个能直接运行的小例子，对应随手记题库里的题目。每个例子都有一个真实的场景，大多会把错误写法和正确写法放在一起比。关键的代码旁边写着“关键：……”。

## 怎么运行

下面的 `D:\tools\codex\software` 是放这个仓库的位置，你的电脑上不一样就换成自己的。

| 编号开头 | 内容 | 手机 | 电脑 |
| --- | --- | --- | --- |
| J、T、V | Java 基础、集合、多线程、虚拟机 | 能（T04、V01、V03 除外） | 能 |
| S、D、N | 算法、设计模式、网络 | 能（N03、N04、N07 除外） | 能 |
| K | Kotlin | 能（K13 除外） | 能，第一次要先编译，大约 10 秒 |
| A | 安卓 | 能 | 不能，要看手机屏幕 |
| U | 单元测试 | 不能 | 能，第一次大约 1 分钟 |

### 在手机上

1. 用数据线连上手机，打开 USB 调试，在 PowerShell 里运行下面这句，手机上点“继续安装”。装一次就行，以后不用连电脑。

```powershell
D:\tools\codex\software\interview\run.bat install
```

2. 打开“开发案例”，点上面的“Java”“Kotlin”“安卓”只看一类，也可以搜编号或者关键字，例如 `J05`、`Handler`。
3. Java、Kotlin 案例打开就会自动运行，结果显示在下面，点“重新运行”可以再看一次。安卓案例自己点页面上的按钮。
4. 右上角的“看代码”是这个案例的源码，关键的几行标了黄色。

连着数据线时，也可以在电脑上输入编号，手机直接打开那个安卓案例，例如 `D:\tools\codex\software\interview\run.bat A05`。

### 在电脑上

1. 点开始菜单，输入 `PowerShell`，按回车，打开一个窗口。
2. 粘贴下面这句，把编号换成想看的，按回车。

```powershell
D:\tools\codex\software\interview\run.bat J05
```

3. 等几秒，结果就打印在这个窗口里。改了代码，保存后再运行一次就能看到新的结果，不用另外编译。

不记得编号：什么都不输入，双击 `run.bat`，会列出全部案例，再输入编号或者关键字。

也可以用 Android Studio 打开这个文件夹，打开案例的文件，点 `main` 左边的绿色三角。

### 只能在电脑上运行的 8 个

| 编号 | 案例 | 为什么手机上不行 | 在电脑上这样运行 |
| --- | --- | --- | --- |
| T04 | 死锁 | 两个线程死锁以后，要让 Java 自己报告“谁在等谁”。报告用的工具（ThreadMXBean）只有电脑上的 Java 才有。 | `D:\tools\codex\software\interview\run.bat T04` |
| V01 | 垃圾回收 | 要数出垃圾回收了几次、内存分成哪几块。查这些的工具（ManagementFactory）只有电脑上的 Java 才有。 | `D:\tools\codex\software\interview\run.bat V01` |
| V03 | 类的加载 | 要自己读一个 class 文件，再把它变成类。手机上的代码是 dex 格式，不能这样加载。手机上怎么加载类，看案例 A48。 | `D:\tools\codex\software\interview\run.bat V03` |
| N03 | 三次握手、四次挥手 | 要运行 netstat 命令，看连接现在是什么状态。手机为了保护隐私，不让 App 看这些。 | `D:\tools\codex\software\interview\run.bat N03` |
| N04 | HTTP 与 HTTPS | 要先用电脑上 JDK 自带的 keytool 做一张证书，手机上没有这个工具。 | `D:\tools\codex\software\interview\run.bat N04` |
| N07 | 断点上传 | 要用 Java 自带的小服务器（HttpServer）来接收上传的文件，手机上没有。 | `D:\tools\codex\software\interview\run.bat N07` |
| K13 | 内联函数 | 要数出每次多占了多少内存。数这个的工具（ThreadMXBean）只有电脑上的 Java 才有。 | `D:\tools\codex\software\interview\run.bat K13` |
| U01 | 单元测试 | 单元测试是写代码时在电脑上跑的，由 Gradle 运行。它的好处正是不用手机，一秒就知道对不对。 | `D:\tools\codex\software\interview\run.bat U01` |

手机 App 里也能找到它们，会写着“在电脑上运行”，代码照样能看。

### 运行不了的时候

| 看到什么 | 怎么办 |
| --- | --- |
| `JDK 17 or newer not found` | 没找到 Java。把环境变量 `JAVA_HOME` 设成 JDK 17 的文件夹，这台电脑上是 `D:\tools\java\java17` |
| 没有找到 Android Studio | 只有 K 开头的案例会这样，编译 Kotlin 要用到它。把环境变量 `ANDROID_STUDIO` 设成它的安装目录 |
| 没有连接手机 | 只有 A 开头的案例和 `install` 会这样。插上数据线，打开手机的“USB 调试” |
| `INSTALL_FAILED_USER_RESTRICTED` | 小米手机要先解锁屏幕，再点弹出来的“继续安装” |

题库里每道题的答案后面都有“案例详细讲解”，按钮名字、先后顺序和结果跟手机上一样，可以对着看。

## 案例清单


### Java 基础（12 个）

手机、电脑都能运行，代码在 `cases/src/main/java/com/demo/basics`

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| J01 | 抽象类与接口 | 共同流程在抽象类里只写一次；“能预约”是额外能力，用接口，随便哪个类都能加。 | 抽象类与接口的区别？ |
| J02 | final、static、synchronized | final 的列表仍然能加东西；static 所有对象共用一份；不加 synchronized 数量会少。 | 分别讲讲 final、static 和 synchronized 可以修饰什么，以及修饰后的作用？ |
| J03 | String、StringBuffer、StringBuilder | 用 String 拼慢几十倍；StringBuilder 被多个线程同时用会丢字，StringBuffer 不会。 | 请简述一下 String、StringBuffer 和 StringBuilder 三者的区别？ |
| J04 | ==、equals、hashCode | 三种写法放进 HashSet 的结果不同；对象放进去之后再改字段，就找不到了。 | “equals” 与 “==”、“hashCode” 的区别和使用场景？<br>谈谈如何重写 equals() 方法？为什么还要重写 hashCode()？ |
| J05 | 深拷贝与浅拷贝 | 浅拷贝把旧订单也改了；深拷贝没有。 | Java 中深拷贝与浅拷贝的区别？ |
| J06 | Error 与 Exception | 三类问题分别怎么处理；finally 的执行顺序；自动关闭资源。 | 谈谈 Error 和 Exception 的区别？ |
| J07 | 反射 | 同一段代码能处理两个不同的类；能读私有字段；代价是比直接调用慢。 | 什么是反射机制？反射机制的应用场景有哪些？ |
| J08 | 泛型的类型擦除 | List&lt;Integer> 里真的塞进了字符串；取出来的时候才崩；怎么把类型“偷偷”留下来。 | 谈谈你对 Java 泛型中类型擦除的理解，并说说其局限性？ |
| J09 | IO 流 | 字节流按字节切会把汉字切坏；加缓冲后快很多。 | Java 中 IO 流分为几种？它们之间有什么区别？ |
| J10 | String 不可变、length() 到底数的是什么 | key 能改就会找不到；一个表情算 2 个长度，直接截断会变成乱码。 | String 为什么要设计成不可变的？<br>请说说 Java 中 String.length() 的运作原理？ |
| J11 | 注解 | 注解自己什么都不做，是读它的代码在干活；保留到什么时候由 @Retention 决定。 | 说说你对 Java 注解的理解？ |
| J12 | 成员变量、局部变量、静态变量，什么时候创建、什么时候回收 | 局部变量每次都是新的；成员变量跟着对象走；静态变量一直在，被它拿住的对象也回收不了。 | 谈一谈 Java 成员变量、局部变量和静态变量的创建和回收时机？ |

### 集合（7 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| J13 | List、Set、Map | 同样的数据放进不同的集合，结果和顺序都不同；查找时速度差很多。 | 谈谈 Java 中 List、Set 以及 Map 的区别？ |
| J14 | ArrayList 与 LinkedList | 按位置取，ArrayList 快得多；在最前面插入，LinkedList 快；在中间插入，LinkedList 并不快。 | 谈谈 ArrayList 和 LinkedList 的区别？ |
| J15 | ArrayList 的扩容 | 直接看到内部数组什么时候变大、变成多大；提前说好大小能省多少次搬家。 | 说一说 ArrayList 的扩容机制？ |
| J16 | HashMap 内部长什么样 | 直接打印出 16 个格子里各放了谁；第 13 个放进去时变成 32 格；哈希值全都一样时有多慢。 | HashMap 的实现原理？ |
| J17 | HashMap、Hashtable、ConcurrentHashMap | HashMap 会丢数据；另外两个不丢，但 ConcurrentHashMap 快；“先查再放”两步合起来仍然会算错。 | 请说一下 HashMap 与 HashTable 的区别？<br>谈谈对于 ConcurrentHashMap 的理解？ |
| J18 | LinkedHashMap 与 LRU 缓存 | 每一步之后缓存里是谁；和“先进先出”比，常看的图片不会被扔掉。 | 请简述 LinkedHashMap 的工作原理和使用场景？ |
| J19 | 线程安全的集合 | 普通列表边遍历边删会崩；CopyOnWriteArrayList 不会，但每次写都要抄一份，写多了很慢。 | 谈一谈 Java 线程安全的集合有哪些？各有什么特点？ |

### 多线程（11 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| T01 | 使用多线程的方式、run() 与 start() | 四种方式各在哪个线程里查；调 run() 是一个个查，要 900 毫秒，调 start() 是同时查，只要 300 毫秒。 | Java 中使用多线程的方式有哪些？<br>请谈谈 Thread 中 run() 与 start() 方法的区别？ |
| T02 | 线程的状态、阻塞的原因 | 每一步都打印出线程当时的真实状态；等对方发数据时，状态显示的是 RUNNABLE；interrupt() 能叫醒谁。 | 说一下线程的几种状态？<br>谈谈线程阻塞的原因？ |
| T03 | 多线程同步、怎样保证线程安全 | 不加锁、用两把不同的锁都会超卖，synchronized、ReentrantLock、AtomicInteger 都正好；不共享、不修改、一步完成也能保证安全。 | 如何实现多线程中的同步？<br>如何保证线程安全？ |
| T04 | 死锁 | 真的死锁，并让 Java 自己报告谁在等谁；再看两种改法都能正常转完。 | 谈谈线程死锁，如何有效的避免线程死锁？ |
| T05 | volatile、synchronized、JMM（Java 内存模型） | 不加 volatile，下载线程看不到新值；volatile 加不对数，synchronized 才对；单例要两次检查，还要加 volatile。 | 说一下 synchronized 和 volatile 关键字的区别？<br>什么是 JMM？它存在哪些问题？该如何解决？ |
| T06 | ThreadLocal | 日期工具大家共用会出错，每个线程一份就对了；用完忘了 remove，下一个请求会读到上一个人；要算总数，不能用 ThreadLocal。 | 谈谈 ThreadLocal 用法和原理？<br>说说 ThreadLocal 的使用场景？与 Synchronized 相比有什么特性？ |
| T07 | sleep 与 wait、notify 与 notifyAll | sleep 时小红进不来，wait 时可以；notify 叫错了人，大家都等下去，notifyAll 就没事。 | 谈谈 Java 线程中 notify 和 notifyAll 方法有什么区别？<br>谈一谈线程 sleep() 和 wait() 方法的区别？ |
| T08 | 线程池 | 客人依次交给谁，第 8 桌被拒绝；四种拒绝策略各怎么做；和每次都新建线程比快多少。 | 什么是线程池？如何创建一个线程池？ |
| T09 | BlockingQueue | 台子满了厨师自动停下，空了服务员自动等；再自己写一个，只要一把锁和两个等待条件；最后看四种放法、四种取法有什么不同。 | 什么是 BlockingQueue？请分析一下其内部原理并谈谈它的使用场景？ |
| T10 | Atomic、悲观锁与乐观锁、几种常见的锁 | 悲观锁、乐观锁都能加对，谁更快；乐观锁怎么发现别人改过；可重入锁、公平锁、读写锁各有什么特点。 | 谈一谈 Java 中几种常见锁以及它们的使用场景？<br>什么是悲观锁和乐观锁？<br>Java 中为什么会出现 Atomic 类？试分析它的原理和缺点？ |
| T11 | 多线程同步的五个场景 | 卖票、停止下载、互相转账、做菜上菜、等三个接口：每个先看错误写法会怎样，再看 synchronized、volatile、固定加锁顺序、wait 和 notifyAll、CountDownLatch 怎么解决。 | 多线程同步问题是怎么产生的？有哪些常见场景，分别怎么解决？ |

### 虚拟机（4 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| V01 | 垃圾回收 | 内存先涨后降；互相引用的两个对象照样能回收；被列表拿着的，怎么回收都降不下来。 | 请简要谈一谈 Java 中的垃圾回收机制？<br>请谈谈 Java 的内存回收机制？ |
| V02 | 强、软、弱、虚引用 | 同一次回收，四种引用谁还在、谁没了；内存快满时软引用才被清掉。 | 回答一下什么是强、软、弱、虚引用以及它们之间的区别？ |
| V03 | 类的加载 | 什么时候才真正加载；初始化的先后顺序；同一个类被两个加载器加载，会变成两个不同的类。 | 简述 JVM 中类的加载机制与加载过程？ |
| V04 | JVM、Dalvik、ART：解释执行与编译执行 | 前几次慢（一边看一边翻译），后来快好几倍（已经编译成机器码）。 | JVM、Dalvik、ART 三者的原理和区别？ |

### 算法与数据结构（6 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| S01 | 冒泡排序和优化 | 每一轮把最大的“冒”到最后；加两个小优化后，比较次数少了多少。 | 什么是冒泡排序？如何去优化？ |
| S02 | 快速排序和优化 | 每次选一个数，小的放左边、大的放右边；数据本来就有序时，选第一个数会非常慢，随机选就没事。 | 什么是快速排序？如何优化？ |
| S03 | 单链表：增删、反转、找环、找相交 | 反转时箭头怎么一个个掉头；快慢两个指针怎么在环里相遇；两条链表在哪里汇合。 | 请用 Java 实现一个简单的单链表？<br>如何反转一个单链表？<br>谈一谈如何判断一个链表有环？<br>如何判断单链表交叉？ |
| S04 | 二叉树、红黑树为什么存在 | 画出一棵树和四种遍历顺序；按顺序插入时，普通的树会歪成一条线，红黑树不会。 | 手写二叉树结构？<br>什么是红黑树？为什么要用红黑树？ |
| S05 | 循环队列 | 数组一直是 5 格，不用搬动；和每次都整体往前挪一格比，差多少。 | 说说循环队列？它有哪些应用场景？ |
| S06 | 时间复杂度和空间复杂度 | 数据变成 10 倍时，各种写法的次数变成多少倍；用空间换时间。 | 谈谈你对时间复杂度和空间复杂度的理解？ |

### 设计模式（9 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| D01 | 单例模式 | 20 个线程同时要，简单的懒汉式会造出好几个；其他写法都只有一个；反射能破坏大部分写法。 | 请简要谈一谈单例模式？ |
| D02 | 面向对象的六大原则 | 坏写法每加一种都要改老代码；好写法只加一个新类，老代码一行不动。 | 对于面向对象的六大基本原则了解多少？ |
| D03 | 三种工厂模式 | 简单工厂、工厂方法、抽象工厂分别解决什么问题，加新类型时要改哪里。 | 请列出几种常见的工厂模式并说明它们的用法？ |
| D04 | 代理模式：静态代理、动态代理 | 静态代理每个方法都要手写；动态代理一段代码管所有接口；只写接口、没写实现，也能发请求。 | 什么是代理模式？如何使用？Android源码中的代理模式？<br>静态代理和动态代理的区别，什么场景使用？ |
| D05 | 建造者模式，以及单例、工厂、建造者怎么选 | 一长串参数很容易写错位置，编译器也发现不了；建造者写法一眼看懂，还能检查。 | 谈一谈单例模式，建造者模式，工厂模式的使用场景？如何合理选择？ |
| D06 | 原型模式 | 每次重新创建要 5 次；复制模板只要 1 次。 | 谈谈你对原型模式的理解？ |
| D07 | 策略模式 | 坏写法是一长串 if；好写法每种算法一个类，换算法只换一个对象，还能自动选最便宜的。 | 请谈谈策略模式原理及其应用场景？ |
| D08 | 责任链模式 | 请求一层层进去，结果一层层出来；中间任何一层都能直接返回，后面就不执行了。 | 谈一谈责任链模式的使用场景？ |
| D09 | 项目里常见的设计模式 | 观察者、适配器、装饰者、模板方法，四个小例子，每个只有几行。 | 说说项目中用到的设计模式和使用场景？ |

### 网络（7 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| N01 | 一次 HTTP 请求的全过程、POST 的参数放在哪 | HTTP 其实就是一段有格式的文字；GET 参数在地址里，POST 参数在空行后面的请求体里。 | 请简述一次 HTTP 网络请求的过程？<br>Post 中请求参数放在了哪个位置？ |
| N02 | TCP、UDP、Socket | TCP 一条不少、顺序不乱，但会“粘”在一起；UDP 一条是一条，对方来不及收就丢了。 | 说一说 HTTPS、UDP、Socket 之间的区别？ |
| N03 | 三次握手、四次挥手 | LISTENING → ESTABLISHED → CLOSE_WAIT / FIN_WAIT_2 → TIME_WAIT，和书上画的一样。 | 谈一谈 TCP/IP 三次握手、四次挥手过程？ |
| N04 | HTTP 与 HTTPS | 同样发一个密码，偷看的人在 HTTP 里能直接看到，在 HTTPS 里只看到乱码；证书不对时连不上。 | 请简述 Http 与 Https 的区别？ |
| N05 | TCP/IP 分层 | 同一段 HTTP 文字，每往下一层就多一个头；收到的人反过来一层层拆开。 | TCP/IP 协议分为哪几层？TCP 和 HTTP 分别属于哪一层？ |
| N06 | HTTP 为什么可靠 | 不管它，收到的句子缺字；加上“编号、确认、重发”（TCP 就是这么做的），一定完整。 | 为什么说Http是可靠的数据传输协议？ |
| N07 | 断点上传 | 一次性上传每次都从头来；切成小块上传，断了只补没传的；最后核对内容一个字节不差。 | 假如让你实现断点上传功能，你认为应该怎样去做？ |

### Kotlin（22 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| K01 | Kotlin 有哪些特性 | 结果一样，代码少一大半；而且少写的正好是最容易出错的部分。 | 请简述一下什么是 Kotlin？它有哪些特性？ |
| K02 | @JvmOverloads | 用反射列出真正生成了哪些方法，加不加注解一目了然。 | Kotlin 中注解 @JvmOverloads 的作用？ |
| K03 | List 与 MutableList | List 只是“不让你改”，不是“不会变”；怎样才能真正保护住。 | Kotlin 中 List 与 MutableList 的区别？ |
| K04 | Kotlin 的单例 | 每种写法什么时候才创建；20 个线程同时用，创建了几次。 | Kotlin 中实现单例的几种常见方式？ |
| K05 | data class | 只多写一个 data，比较、打印、复制就都有了；还有三个容易踩的坑。 | 谈谈你对 Kotlin 中的 data 关键字的理解？相比于普通类有哪些特点？ |
| K06 | 委托属性 | by lazy 什么时候才执行；自己写一个委托，赋值就等于存进文件。 | 什么是委托属性？请简要说说其使用场景和原理？ |
| K07 | with、apply、run、let、also | 每个函数返回的到底是“自己”还是“最后一行”；遇到空时哪些还能用。 | 请举例说明 Kotlin 中 with 与 apply 函数的应用场景和区别？ |
| K08 | Unit、Void、Nothing | Kotlin 写一个就够；Java 的 void 不能当类型，要多写一遍或者 return null。 | Kotlin中 Unit 类型的作用以及与Java中 Void 的区别？ |
| K09 | infix 中缀函数 | to、until 其实都是普通函数；自己也能写；和加减号混用时谁先算。 | Kotlin 中 infix 关键字的原理和使用场景？ |
| K10 | 可见性修饰符 | 编译成 Java 之后各自变成了什么；internal 在 Java 里名字会变得很怪。 | Kotlin中的可见性修饰符有哪些？相比于 Java 有什么区别？ |
| K11 | Kotlin 和 Java 混用要注意什么 | 同一个 Java 方法，三种接法，只有一种会崩；各个注解在 Java 那边的效果。 | 你觉得 Kotlin 与 Java 混合开发时需要注意哪些问题？ |
| K12 | 解构 | 各种能解构的地方；给类中间加一个字段之后，解构悄悄错位。 | 在 Kotlin 中，何为解构？该如何使用？ |
| K13 | 内联函数 | 不内联时每次多创建一个对象，直接数出占了多少内存；reified 能知道真实类型。 | 在 Kotlin 中，什么是内联函数？有什么作用？ |
| K14 | 构造方法 | init、属性、次构造方法谁先执行；父类构造时调用子类方法，val 也会是 null。 | 谈谈Kotlin中的构造方法？有哪些注意事项？ |
| K15 | Sequence | 打印每一步的顺序；普通集合把 100 万个全处理完，Sequence 只看了 6 个。 | 谈谈 Kotlin 中的 Sequence，为什么它处理集合操作更加高效？ |
| K16 | 协程 | 等待时线程没有闲着；同时请求省一半时间；一个失败或页面关闭，其余的自动取消。 | 请谈谈 Kotlin 中的 Coroutines，它与线程有什么区别？有哪些优点？ |
| K17 | 为什么协程比线程轻量 | 1 万个协程只多用十来个线程；1000 个任务各开一个线程，就要 1000 个；再看协程怎么“记住做到哪一步”。 | 为什么协程比线程要轻量？ |
| K18 | 安全地处理可空类型 | 同样三个用户，!! 会崩，其他写法不会；每个符号遇到空时的结果。 | Kotlin中该如何安全地处理可空类型？ |
| K19 | Any 与 Object | Any 编译后就是 Object；但方法少，也不能装 null；Any、Unit、Nothing 的位置。 | 说说 Kotlin中 的 Any 与Java中的 Object 有何异同？ |
| K20 | 数字没有隐式转换 | 不写清楚会算错；各种转换遇到特殊情况的结果。 | Kotlin中的数据类型有隐式转换吗？为什么？ |
| K21 | object 表达式与 lambda | 循环里创建 3 次，得到几个不同的对象；this 指的是谁；移除监听为什么会失败。 | 分别通过对象表达式 object 和 lambda 表达式实现的函数式接口内部有何不同？ |
| K22 | 集合遍历 | 八种写法的输出；return 在 forEach 里会直接结束整个函数。 | Kotlin 中集合遍历有哪几种方式？ |

### 四大组件与基础（10 个）

从这里开始是安卓案例，要在手机上看，代码在 `app/src/main/java/com/demo/cases`

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A01 | Activity 与 Fragment 通信 | 点左边的按钮，右边马上变，还写着是用哪种办法送来的。 | Activity 与 Fragment 之间常见的几种通信方式？ |
| A02 | 四种启动模式 | 连点两次，看任务栈里是多了一个，还是用原来的那个。 | 谈谈 Android 中几种 LaunchMode 的特点和应用场景？<br>Activity 中 onNewIntent 方法的调用时机和使用场景？ |
| A03 | 系统广播与本地广播 | 两种广播各用多少微秒；清单里注册的接收器为什么收不到。 | BroadcastReceiver 与 LocalBroadcastReceiver 有什么区别？ |
| A04 | Context 怎么选 | 同一句代码，用 Application 的会崩，用 Activity 的没事。 | 对于 Context，你了解多少? |
| A05 | IntentFilter 怎么匹配 | 七个 Intent 逐个试，哪些能匹配到，哪些不能。 | IntentFilter 是什么？有哪些使用场景？匹配机制是怎样的？ |
| A06 | Service 与 IntentService | start、bind 的先后顺序不同，生命周期怎么走；任务怎么排队。 | 谈一谈 startService 和 bindService 方法的区别，生命周期以及使用场景？<br>Service 如何进行保活？<br>IntentService 的应用场景和内部实现原理？ |
| A07 | ContentProvider 三兄弟 | 数据存在另一个进程里；加一条之后，界面自己刷新。 | 简单介绍下 ContentProvider 是如何实现数据共享的？<br>说说 ContentProvider、ContentResolver、ContentObserver 之间的关系？ |
| A08 | 横竖屏切换与 ViewModel | 三个计数，转一下屏幕，哪个会变回 0。 | 说下切换横竖屏时 Activity 的生命周期变化？<br>ViewModel 的出现是为了解决什么问题？并简要说说它的内部原理？ |
| A09 | Intent 能传多大的数据 | 超过 1 MB 会报异常；800 KB 更坑：不报错，整个 App 直接没了。 | Intent 传输数据的大小有限制吗？如何解决？ |
| A10 | App 启动流程与优化 | 每一步在第几毫秒；换四种初始化方式重启，对比多久看到首页。 | 说说 Activity 加载的流程？<br>请谈谈 App 的启动流程？<br>说一下你是如何优化 App 启动过程的？ |

### 消息机制与异步（5 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A11 | Handler 消息机制 | 消息按时间排队；没有消息时，主线程几乎不用 CPU。 | 谈谈 Android 中消息机制和原理？<br>试从源码角度分析 Handler 的 post 和 sendMessage 方法的区别和应用场景？<br>Handler 中有 Loop 死循环，为什么没有阻塞主线程，原理是什么？ |
| A12 | 子线程用 Handler、HandlerThread | 不准备 Looper 会报什么错；HandlerThread 怎样一条条按顺序做。 | HandlerThread 的使用场景和实现原理？<br>为什么在子线程中创建 Handler 会抛异常？ |
| A13 | 子线程更新界面 | 直接改会报什么错；三种正确的写法。 | 谈谈你对 Activity.runOnUiThread 的理解？<br>Android 的子线程能否做到更新 UI？<br>请谈谈 invalidate() 和 postInvalidate() 方法的区别和应用场景？ |
| A14 | AsyncTask | 四个进度条：默认一个接一个，放进线程池才会一起走。 | AsyncTask 的优点和缺点？内部实现原理是怎样的？ |
| A15 | 同步屏障 | 同样先发的消息，有屏障时，后发的异步消息先执行。 | 请谈谈什么是同步屏障？ |

### 界面与动画（20 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A16 | 补间动画与属性动画 | 两个球都移到右边，点它们：一个点不到，一个点得到。 | Android 补间动画和属性动画的区别？ |
| A17 | 插值器与估值器 | 七个小球同时出发，按不同的曲线跑；一个球走抛物线。 | 谈一谈属性动画的插值器和估值器？ |
| A18 | 让 View 移动的八种办法 | 每种移完之后，left 和 x 各变了没有。 | Android 中 View 的几种位移方式的区别？ |
| A19 | 事件分发 | 按一下，日志按顺序打出谁先收到、谁拦下、谁处理。 | 说一下 Android 中的事件分发机制？ |
| A20 | ViewPager 嵌套滑动 | 同一个轮播图，有冲突时滑不动，解决后能滑。 | 为什么 ViewPager 嵌套 ViewPager，内部的 ViewPager 滚动没有被拦截？ |
| A21 | 自定义 View 与 ViewGroup | 左右两个圆环，左边少写两步，大小和边距就不对。 | 谈谈自定义 View 的流程？<br>谈一谈自定义 View 和 ViewGroup 的流程以及区别？ |
| A22 | RecyclerView 与 ListView 的缓存 | 滑过近 80 行，各新建了几个 View。 | 有针对 RecyclerView 做过哪些优化？<br>谈谈你是如何优化 ListView 的？<br>谈谈 RecyclerView 的缓存机制？ |
| A23 | 列表的几种刷新方式 | 被刷新的行会闪一下黄色，每行都写着刷新过几次。 | 谈一谈 RecyclerView.Adapter 的几种数据刷新方式有何不同？ |
| A24 | 自定义 LayoutManager | 同一个列表，换四种摆法；叠卡片是自己写的。 | 谈一谈自定义 RecyclerView.LayoutManager 的流程？ |
| A25 | 获取宽高与 View.post | 加完马上问是 0，用四种办法能拿到真正的大小。 | 谈一谈获取View宽高的几种方法？<br>View.post() 为什么可以获取到宽高信息？ |
| A26 | inflate 与 XML 解析 | 传 null，卡片的宽高就丢了；还有自己动手解析一遍 XML。 | 关于LayoutInflater，它是如何通过 inflate 方法获取到具体View的？<br>请说说 View.inflate 和 LayoutInflater.inflate 的区别？ |
| A27 | 布局效率对比 | 同样 8 个 View，不同写法各量了多少次、用了多久。 | 你认为 LinearLayout、FrameLayout 和 RelativeLayout 哪个效率高, 为什么？<br>有用过ConstraintLayout吗？它有哪些特点？<br>谈谈布局优化的技巧？ |
| A28 | Window、DecorView 与悬浮窗 | 从按钮一层层找到最外面；再加一个能拖的悬浮球。 | Window 和 DecorView 是什么？DecorView 又是如何和 Window 建立联系的?<br>说说你对 Window 和 WindowManager 的理解？<br>谈一谈 Activity、View 和 Window 三者的关系？ |
| A29 | WindowInsets | 不处理时标题和时间叠在一起；键盘弹出时能知道它多高。 | 有了解过WindowInsets吗？它有哪些应用场景？ |
| A30 | SurfaceView 与 TextureView | 把主线程卡住 2 秒，三个小球只有一个还在动。 | 谈一谈 SurfaceView 与 TextureView 的使用场景和用法？ |
| A31 | 界面刷新机制 | 改 100 次文字只画 1 次；主线程一忙，柱子就变红。 | 简述一下 Android 中 UI 的刷新机制？ |
| A32 | 自己画文字与取尺寸 | 左边的长文字冲出去了，右边自动换行。 | getDimension、getDimensionPixelOffset 和 getDimensionPixelSize 三者的区别？<br>请谈谈源码中 StaticLayout 的用法和应用场景？ |
| A33 | Fragment 生命周期与懒加载 | replace 和 hide 各走哪些方法；滑到哪页，才加载哪页。 | 谈一谈如何实现 Fragment 懒加载？<br>请谈谈 Fragment 的生命周期？ |
| A34 | ViewDragHelper 拖拽 | 左滑出现删除；拖动小球，松手自动贴边。 | 有了解过 ViewDragHelper 的工作原理吗？ |
| A35 | 通知与小部件（RemoteViews） | 通知栏里的进度条和按钮，点按钮会加 10%。 | 什么是 RemoteViews？使用场景有哪些？ |

### 性能优化（8 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A36 | 内存泄漏与迷你 LeakCanary | 关掉页面后，坏的写法内存还占着，好的写法被回收了。 | 一般什么情况下会导致内存泄漏问题？如何解决<br>自定义 Handler 时如何有效地避免内存泄漏问题？<br>谈一谈 LeakCanary 的工作原理？<br>MVP 中你是如何处理 Presenter 层以防止内存泄漏的？ |
| A37 | 大图加载与 Bitmap 内存 | 同一张照片，原图占 46 MB，按控件大小加载不到 3 MB。 | 哪些情况下会导致OOM问题？如何解决？<br>对于 Android 中图片资源的优化方案你知道哪些？<br>如何处理大图的加载？<br>请谈谈如何加载Bitmap并防止内存溢出？<br>如何计算一张图片所占的内存空间大小？ |
| A38 | WebP、SVG、GIF | 四种格式各多大；放大 8 倍，位图糊了，矢量图还清楚。 | webp 和 svg 格式的图片各自有什么特点？应该如何在 Android 中使用？<br>对于 GIF 格式的图片加载有什么思路和建议？ |
| A39 | ANR 与崩溃 | 卡住主线程，看门狗会打印卡在哪一行；还能查上次为什么退出。 | ANR 出现的场景以及解决方案？<br>Android Native Crash 问题如何分析定位？ |
| A40 | ArrayMap、SparseArray、LruCache、内存抖动 | 装同样的东西各占多少内存；缓存满了先扔谁。 | 谈谈 Android 中内存优化的方式？<br>谈谈 ArrayMap 和 HashMap 的区别？<br>简要说说 LruCache 的原理？<br>Android 中为什么推荐用 SparseArray 代替 HashMap？ |
| A41 | 网络优化与 OkHttp 拦截器 | 拦截器一层层进出；连接复用、一起发、有缓存，各快多少。 | 谈谈如何对网络请求进行优化？<br>说说 HttpClient 与 HttpUrlConnection 的区别？为何前者会被替代？<br>谈谈网络请求中的拦截器 - Interceptor 的实现原理和使用场景？<br>谈一谈 Android P 禁用 HTTP 协议对我们开发有什么影响？ |
| A42 | WebView 与 JS 互调 | 网页上前三个按钮，用三种办法调 App；App 也能改网页。 | 谈谈如何对 WebView 进行优化？<br>Java 与 JS 代码如何互调？有做过相关优化吗？ |
| A58 | 电量优化 | 同样等 3 秒，一直问和等通知，各用多少 CPU。 | 说说 App 的电量优化？ |

### 系统与进程通信（7 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A43 | 拆开 APK：瘦身、签名、混淆、64k | 包里每一部分占多大，有多少个方法，用了哪几种签名。 | 该如何给 Apk 瘦身？<br>谈谈代码混淆的步骤？<br>谈一谈 Android 的签名机制？不同版本下的签名有什么不同？<br>谈谈安卓 Apk 构建的流程？<br>请简述 Apk 的安装过程？<br>有没有遇到 64k 问题，应该如何解决？ |
| A44 | 系统架构、唯一 ID、各版本变化 | 哪些 ID 还能拿到；以前的写法在新系统上怎么报错。 | JVM、Dalvik、ART 三者的原理和区别？<br>请简要谈谈 Android 系统的架构组成？<br>请说一下 Android 7.0 的新特性？<br>简述一下 Android 8.0、9.0 分别增加了哪些新特性？<br>谈谈 Android 10 更新了哪些内容？如何进行适配?<br>如何获取 Android 设备唯一 ID？ |
| A45 | Binder、AIDL、Messenger | 让另一个进程干活、报进度；让它崩掉，自己没事。 | 请回答一下 Android 中进程间通信有哪些方式？<br>请谈谈你对 Binder 机制的理解？<br>什么是 AIDL？它的使用场景是什么？ |
| A46 | SharedPreferences 与几种存储 | commit 卡多久，apply 卡多久；数据库用不用事务差几倍。 | SharedPreferences 是线程安全的吗？它的 commit 和 apply 方法有什么区别？<br>分别介绍下你所知道的 Android 中几种存储方式？ |
| A47 | Serializable 与 Parcelable | 传 1 个和传 1000 个订单，两种办法各用多久、占多大。 | Serializable 和 Parcelable 有哪些区别？ |
| A48 | 热修复与类加载器 | 电费算错了；打上补丁重启，就算对了。 | PathClassLoader 和 DexClassLoader 有何区别？<br>简述下热修复的原理？ |
| A57 | 对反射的限制 | 同样是反射，公开的、灰名单、黑名单，结果不同。 | 如何绕过 Android 9.0 针对反射的限制？ |

### 框架原理与架构（8 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| A49 | Lifecycle 与 LiveData | 用按钮控制假页面的状态，看观察者什么时候收到通知。 | 什么是Lifecycle？请分析其内部原理和使用场景？ |
| A50 | 40 行写一个 EventBus | 发一个事件，两个互不认识的页面都收到，还在不同的线程。 | 说说 EventBus 的实现原理？ |
| A51 | Glide 的四级缓存 | 同一张图加载四次，每次从哪里来，用了多久。 | 谈一谈 Glide 中的缓存机制？ |
| A52 | ButterKnife 的原理 | 反射绑定和生成代码绑定，效果一样，各要多久。 | 请说说依赖注入框架 ButterKnife 的实现原理？ |
| A53 | RxJava 背压 | 生产快、处理慢，五种办法各积压多少、丢掉多少。 | 谈一谈 RxJava 背压原理？ |
| A54 | MVC、MVP、MVVM | 同一个登录页写三遍；登录时转屏，只有 MVVM 还有结果。 | 请谈谈你对 MVC 和 MVP 的理解？<br>什么是 MVVM？你是如何将其应用于具体项目中的？ |
| A55 | 屏幕适配 | 同一个按钮在四种屏幕上各占多宽，绿色才是对的。 | 谈谈你是如何适配更多机型的？ |
| A56 | 埋点与 AOP | 业务代码里没写埋点，点按钮照样有记录。 | 什么是 AOP？在 Android 中它有哪些应用场景？<br>请谈谈你会如何实现数据埋点？ |

### 工程化（1 个）

| 编号 | 案例 | 看什么 | 对应的题目 |
| --- | --- | --- | --- |
| U01 | 单元测试 | 不开手机，1 秒内知道电费算得对不对；代码改坏了，马上告诉你哪一条错了。 | 说说你是如何进行单元测试的？以及如何应用在 MVP 和 MVVM 中？ |

## 没有案例的题目

- **谈谈你对 Android 性能优化方面的了解**：范围大，按这个顺序看一组：A10 → A27 → A31 → A36 → A40 → A37 → A39 → A41 → A42 → A43 → A58。
- **如何优化 Gradle 的构建速度**：不是代码，题库的答案里写了两条命令，自己跑一遍就能对比。
- **JNI**：要装 NDK 才能编译，现在电脑上没有。
- **多渠道打包、迁移到 AndroidX**：是配置方面的事，看题库里的答案。
- **开放性问题 4 道**：没有标准答案，不需要案例。

## 文件夹

| 位置 | 内容 |
| --- | --- |
| `cases` | Java、Kotlin 等案例，还有单元测试。手机和电脑运行的是同一份代码 |
| `app` | 手机 App“开发案例”，安卓案例的代码也在里面 |
| `tools/cases.txt` | 全部案例的清单，`run.bat` 用它 |
| `tools/questions.txt` | 每个案例对应题库里的哪几道题 |
| `app/src/main/assets/cases.txt` | 同一份清单，手机 App 用它 |
| `app/src/main/assets/computer.txt` | 哪些案例只能在电脑上运行，和原因 |
| `tools/Run.java` | `run.bat` 做的事 |
| `tools/patch` | 热修复案例 A48 的补丁源码 |

用时、内存这些数字，每台机器、每次运行都不一样，看谁多谁少就行。
