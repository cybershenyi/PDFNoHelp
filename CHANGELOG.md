# PDF不求人 · PDFNoHelp 更新日志

## 0.23.14 · 粘贴保留格式、印章双向拖动与快速导出改进

- **粘贴保留格式**　粘贴纯文本时沿用原位置的字体、字号、颜色等属性，减少替换表格内容时相邻列跟着移动的情况。
- **双向移动印章**　在主画布或左侧预览里拖动印章，另一处同步更新，拖动时保留鼠标按下的位置。
- **图片和印章锐化**　用锐化滑块微调边缘清晰度，保留透明背景。
- **快速导出**　浮窗显示导出文件的大小，点击按钮即可在访达或文件资源管理器中定位文件。
- **打印兼容性**　修正部分 PDF 导出后因裁剪范围异常而触发的 Acrobat 打印尺寸警告。
- **精简安装包**　打包时清理多余的符号信息，减少磁盘占用。

### English

- **Paste with matching formatting**　Plain text inherits the font, size, color and other attributes at the insertion point. Editing a table cell is less likely to shift the next column.
- **Move stamps in either view**　Drag a stamp on the page or in the sidebar preview. Both views stay in sync and the grab point stays under the pointer.
- **Sharpen images and stamps**　Adjust edge sharpness with a slider while preserving transparency.
- **Quick export**　Check the exported file size and reveal the PDF in Finder or File Explorer directly from the preview.
- **Printing compatibility**　Correct invalid crop bounds on export to prevent page size warnings in Acrobat.
- **Smaller packages**　Remove unnecessary symbols during packaging to reduce disk usage.

## 0.23.13 · 印章二次编辑与图片混合模式

- **继续编辑印章**　选中新盖的印章就能调整大小、角度、颜色和不透明度，保存后重新打开也能接着改。
- **原位修改**　点击印章的透明中心也能选中它，替换或调整时只更新这一枚，同一张图在其他位置的副本保持不变。
- **图片混合模式**　选中 PDF 里的独立图片即可切换正常、正片叠底、滤色等 16 种模式，让白底图片下的正文透出来。

### English

- **Re-edit stamps**　Select a newly placed stamp to adjust its size, angle, color and opacity, even after saving and reopening the PDF.
- **Edit in place**　Click a stamp’s transparent center to select it. Replacing or adjusting that stamp leaves other copies of the same image unchanged.
- **Image blending**　Choose from 16 blend modes for individual images in a PDF, including Normal, Multiply and Screen. Use Multiply to reveal text beneath a white background.

## 0.23.12 · 异形印章等比缩放与 MCP 图标

- **印章保持原比例**　椭圆章、长方章和其他异形章在预览、旋转和导出时都保留原图比例。
- **按长边调整尺寸**　输入长边长度即可查看实际宽高，切换常规章和人名章预设也不会拉伸图片。
- **MCP 图标**　顶栏 MCP 按钮新增对话框图标，方便找到复制给 AI 的入口。

### English

- **Original stamp proportions**　Oval, rectangular and irregular stamps keep their proportions in previews, during rotation and in exported PDFs.
- **Stamp sizing**　Set the longer edge to see both dimensions. Switching between the standard and name stamp presets also preserves the aspect ratio.
- **MCP icon**　A new chat icon makes the Copy to AI button easier to spot in the top bar.

## 0.23.11 · AI 局部修图与一键复制给 AI

- **AI 图像工具**　Windows 和 Mac 均可在左侧面板创建选区，直接在 PDF 上框选局部，输入修图要求，调节边缘融合，选择新建图层或保留候选图。使用前请配置自己的服务商和密钥。
- **一键复制给 AI**　点击顶栏 MCP，把当前文档的连接指令粘贴到已配置本机 MCP 的 AI 对话中。翻页、切换选区和保存后仍可继续。
- **文字原位编辑**　修复部分横向表格中的横排文字误弹斜文字编辑框的问题，按 Esc 提交文字。移除编辑面板顶部多余的空行。
- **更新提醒**　同一正式版本只自动提醒一次，仍可手动检查更新。
- **Mac 快捷操作**　新增 PDF 压缩和访达服务入口，可从访达直接开始图片转 PDF 或压缩 PDF。

### English

- **AI image editing**　On Windows and Mac, choose your provider and enter your API key in the left panel. Select an area on the page, describe the edit, and adjust edge blending. Add the result as a new layer or save it to the gallery for review.
- **Copy to AI**　Click MCP in the top bar and paste the instructions into an AI client connected to the local MCP server. You can keep using them after changing pages, selecting another area, or saving the document.
- **Inline text editing**　Horizontal text in some landscape tables now opens in place. Press Esc to apply your changes. We also removed the empty row above the editing panel.
- **Update notifications**　Automatic reminders appear only once per stable release. You can still check for updates manually.
- **Mac shortcuts**　Compress PDFs in the app, or use Finder’s Services menu to convert images to PDF or compress a PDF.

## 0.23.10

- **批量修改文字**　多选文本框后，可统一修改字体、字号、颜色等属性，一次撤销整批修改。
- **按参照对象对齐**　多选后再单击其中一个对象，粗框标出的对象保持原位，其余对象可向它对齐。再次单击可取消参照。
- **简化编辑视图**　隐藏未选中文字的常驻蓝框，保留悬停和选中提示。
- **改善中文文本分段**　减少同一行地址末尾的短后缀被拆成独立文本框的情况。
- **原位替换印章**　在盖章预览中更换印章图片，保留已调好的位置、角度和其他参数。

## 0.23.9

- **印章跨文档复制**　复制印章后，可在另一份 PDF 的盖章面板里粘贴。图片、尺寸、角度、调色和叠放方式一起保留，位置重新对齐，默认只盖当前页。
- **印章不透明度**　支持 0% 到 100% 调节，预览和导出使用同一设置。调到 0% 时不写入印章。
- **保存时自动盖章**　保存、导出或快速导出时会自动确认待盖的印章。想取消就先点垃圾桶。确认后结束定位，减少重复盖章。
- **快速导出浮窗**　预览放大，停留 10 秒。Mac 版可直接把 PDF 拖到其他应用，悬停或拖动时保留浮窗。
- **最近文件右键菜单**　右键点击文件行或缩略图，即可打开文件，或在访达、文件资源管理器中定位。

## 0.23.8

- **图片直接换页**　在「组织页面」中选中一页，点「替换」就能选图片。图片等比居中，保留原页面尺寸，也可以撤销。
- **导出沿用原名**　普通导出和快速导出都不再追加「-导出」。遇到同名文件自动编号，避免覆盖原件。
- **盖章预览可平移**　滚轮放大后，按住鼠标中键拖动画布查看细节，印章位置保持不变。
- **签名另存副本**　签名面板新增「删除所有签名」。确认后另存为无数字签名的副本，保留原文件，并遵守文档权限限制。
- **表格文字更好选**　改进括号、留白和填写内容的编辑框识别，减少选中相邻文字的情况。
- **高分屏显示**　界面缩放 100% 跟随系统显示比例。当前文档标签下方增加蓝条，首页图标放大，应用名称加粗。

## 0.23.7

- **导出更稳了**　修复部分 WPS 生成的 PDF 因中文作者信息的存储写法变化而导出失败的问题。仍会检查元数据内容是否一致。
- **记住保存位置**　选好文件夹就会记住，即使取消导出或重新打开软件，下次也能接着用。
- **印章调色**　可以微调曝光、饱和度和色相，边调边看效果，也能一键重置。
- **放大预览再盖章**　把鼠标放到位置预览上，滚动滚轮放大细节。点「适合页面」就能看回整页，印章实际大小保持不变。
- **首页更清爽**　挑眉鹅搬到了欢迎页，标题栏给文件标签腾出更多位置。首页还能看到版本、构建时间和两个项目链接。
- **新版提醒**　启动时每天最多检查一次 GitHub 正式版，也可以在「帮助」里手动检查。看到更新内容后可以选择下载、稍后提醒或跳过此版本。

## 0.23.6

- **标题栏对齐**　让挑眉鹅图标、软件名称和主页按钮上下居中，调整界面缩放后也保持对齐。
- **新版工作台**　首页可以搜索和收藏文件，支持列表、网格切换。编辑时可以直接点顶部的「盖章」，底部新增翻页和缩放工具。
- **手动识别文字**　打开扫描件、翻页或进入编辑时不再自动识别。需要时点「识别文字」，选好页码再开始。
- **图片转 PDF 更小了（Mac）**　兼容的 JPG 可以原图嵌入，避免重复压缩。两张扫描图实测从 9.21 MB 降到 1.41 MB，选「压缩」后约 1.01 MB。实际大小取决于图片和设置。
- **同步原版更新**　合入 PdfCraft 的功能更新和问题修复，保留中文字体、盖章和快速导出。

## 0.23.5

- **不嵌入字体也能编辑 PDF**　原文件没有嵌入字体，只要原字体能显示新输入的字，改完就能直接沿用，不用把字体打包进 PDF。
- **小文件依然轻巧**　实测一份 25 页、约 15 KB 的中文 PDF，换了四个汉字，上一版导出约 59 KB，这一版约 16 KB。实际大小取决于原文件和修改内容。
- **中文缺字修复**　修复部分中文 PDF 里的文字无法选中编辑、改完重打开变成问号的问题。原字体缺字时，默认会尝试补上需要的字形。
- **字体嵌入可选**　点右上角「导出」，默认选中「保持原文件方式」。也可以选「仅补必要字形」或「不新增嵌入字体」。选最后一项时，遇到必须补字的情况会提示并停止导出。按 F12 快速导出会沿用上次的字体设置。

## 0.23.4

- **选中替换**　选中一段文字重新输入，会沿用选中开头的字体、字号和粗细。比如只选中金额里的数字，新数字就沿用原来数字的样式。
- **混排编辑**　删掉首位数字，后面的数字和小数点保留原来的格式。把选中的数字删空后接着输入，也能接着用原来的字体。
- **字体与保存**　合并字体列表里的重复项。遇到原字体缺字时，会尝试用备用字体，减少因缺字导致的保存失败。
- **文字对齐**　编辑时可以直接切换左对齐、居中和右对齐。切换时文字保持原位，继续输入时再按所选方向展开。
- **滚轮缩放**　鼠标滚轮每格按固定比例缩放，连续滚动时更容易停在想要的大小。

## 0.23.3

- **图标与名称**　换上挑眉鹅系列图标，应用名称统一为「PDF不求人」。
- **快速导出**　右上角新增「导出」和「快速导出」。首次选择文件夹并导出后，按 F12 就能另存一份，同名文件自动编号。
- **签名文件**　带数字签名的 PDF 也能快速导出。没改过的文件原样复制，改过的会先提醒你。原签名不覆盖后续修改，超出认证权限时不会导出。
- **中文字体**　中文界面显示「宋体」，英文界面显示 SimSun，两种名字都能搜到。补充了备用字体，减少编辑中文时的缺字提示。

## 0.23.2 · 首个正式版

这是「不求人系列」（NoHelp）的 PDF 工具。在 [PdfCraft](https://github.com/storytold/pdfcraft) 的基础上，主要做了这些改进。

- **新图标**　Mac 和 Windows 都用红色印章图标。
- **中文界面**　优化中文显示和字体搜索，把语言、主题和界面缩放放到右上角。
- **文字编辑**　粗体和普通文字分开编辑，斜着的文字可以双击转正修改。
- **多页操作**　支持跨页原位粘贴、一次粘贴到其他所有页、按住 Shift 直线拖动和图层锁定。
- **盖章预览**　可以拖入图片，调整大小、位置和角度。选「正片叠底」时，左侧预览和正文都能看到白底图片下的文字。统一了选项样式，修正选中标记被裁切的问题。
- **Mac 版**　增加图片转 PDF 和系统中文文字识别。
