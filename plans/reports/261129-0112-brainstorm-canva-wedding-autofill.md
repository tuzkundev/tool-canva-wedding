# Brainstorm: Tự động thay ảnh và nội dung vào template Canva cưới

Cập nhật 29/11/2026 10:06: đã tra tài liệu chính thức trên canva.dev, nên đổi hướng khuyến nghị từ "app chạy trong Canva" sang "Canva REST API Autofill".

## Bối cảnh đã chốt
- Gói Canva: **Teams**.
- Đầu ra: thiệp online gửi dạng **link**, slide cưới gửi dạng **video MP4**.
- Quy mô: **30–150 đơn mỗi tháng**, số template ít và cố định.
- Kênh nhận nội dung: **lẫn lộn**, khi thì tin nhắn tự do, khi thì form.

## Quyết định bổ sung (29/11/2026 11:02)
- **Bỏ phần xuất file khỏi phạm vi.** Người dùng tự xuất MP4 và tự chia sẻ link. Công cụ chỉ điền thông tin và trả về link design mới.
- **Dạng công cụ:** một trang web nhỏ chạy trên máy (localhost). Người dùng dán nội dung khách, kéo thả ảnh, chọn template, bấm "Điền", rồi nhận link Canva. Chọn dạng này thay vì gõ lệnh trong terminal vì kéo thả ảnh và xem trước dữ liệu dễ hơn với người không lập trình.
- **AI:** Google Gemini, dùng API key tạo từ Google AI Studio. Key được lưu trong file `.env` trên máy, không đưa lên git.
- **Đăng nhập Canva:** việc tài khoản đã đăng nhập sẵn trên web không cho công cụ quyền gọi API. Công cụ cần một app trong Developer Portal và đi qua bước cấp quyền OAuth một lần. Vì đã đăng nhập sẵn, bước này chỉ là bấm "Allow". Sau đó công cụ tự làm mới token.

## Yêu cầu đã xác nhận qua phỏng vấn (29/11/2026 11:10)
- **Khách gửi dư ảnh, AI tự chọn.**
  - Ảnh cùng theme được xếp chung một slide. Hết theme này mới sang theme khác, ảnh dư của theme chuyển sang slide sau.
  - Nếu tổng số ảnh nhiều hơn số ô, giữ ảnh đẹp nhất, bỏ phần dư và liệt kê những ảnh không dùng.
  - Giữ đúng số slide của template.
- **Một hoặc hai bản tùy đơn.** Công cụ có lựa chọn tạo bản nhà trai và bản nhà gái. Mỗi bản có địa điểm, giờ và thứ tự tên riêng.
- **Nội dung không khớp:** công cụ điền phần khớp và liệt kê phần lệch, người dùng tự sửa tay trong Canva. Chữ dài vẫn điền nguyên văn, không rút gọn.
- **Quy ước tên nhãn:** ô chữ dùng `bride_name`, `groom_name`, `solar_date`…; ô ảnh dùng `sNN_photo_M`, tức slide NN, ảnh thứ M.
- **Đầu vào template:** người dùng dán link design Canva đã gắn nhãn cho mỗi đơn.
- **Gemini dùng gói miễn phí.** Người dùng chấp nhận điều khoản dữ liệu và giới hạn số lượt gọi của gói này.
- **Hoàn thành khi:** với 1 template thiệp và 1 template slide đã gắn nhãn, một đơn mẫu khoảng 40 ảnh tạo ra design mới có đủ trường có dữ liệu, ảnh xếp theo theme trên từng slide, báo cáo trường thiếu và ảnh không dùng. Template gốc không đổi. Mỗi đơn mất không quá 5 phút, kể cả bước xem lại.

## Bằng chứng từ tài liệu Canva (canva.dev, đọc ngày 29/11/2026)
- **Autofill dùng được với gói Teams.** Tài liệu ghi: "Autofill for designs and brand templates is available when your app acts on behalf of a user on Canva Pro …, Canva Teams, or Canva Enterprise. Usage limits will be introduced in the future." Nguồn: `docs/apps/rest-apis/reference/autofills/create-design-autofill-job.md` và `docs/apps/rest-apis/autofill-guide.md`.
- **Không cần Brand Template.** API có chế độ `create_from_design`: lấy một design đã gắn nhãn và tạo ra một design mới. Template gốc vì thế không bị đụng tới.
- **Cách gắn nhãn:** trong trình chỉnh sửa Canva, mở Apps, chọn Bulk Create, chọn Labels, chọn phần tử, rồi thêm Data field. Kiểu trường hỗ trợ gồm text, image (ô ảnh nhận được cả ảnh lẫn video), chart và sheet.
- **Ảnh phải được tải lên thư viện Canva trước** qua API `POST /asset-uploads`, sau đó dùng `asset_id`. API không nhận thẳng URL ảnh bên ngoài, nhưng có API tải ảnh lên từ một URL.
- **Xuất MP4 qua API:** `POST /exports` hỗ trợ `mp4` với độ phân giải 480p, 720p, 1080p hoặc 4k. Giới hạn: mỗi người dùng xuất tối đa 75 lần trong 5 phút và 500 lần mỗi ngày.
- **Giới hạn tốc độ của Autofill:** 60 request mỗi phút cho mỗi người dùng. Mức này dư sức cho 150 đơn mỗi tháng.
- **Điều kiện tài khoản:** bắt buộc bật xác thực hai lớp (MFA). Cần tạo một app trong Developer Portal và bật các quyền (scope) `design:content`, `design:meta` và `asset`.
- **Canva MCP / AI Connector** có sẵn các công cụ `get-design-dataset`, `autofill-design`, `upload-asset-from-url`, `copy-design` và export. Nghĩa là có thể điều khiển cùng luồng này bằng chat trong Claude hoặc ChatGPT.
- Tôi **không tìm thấy API** nào để bật chế độ "ai có link đều xem được" hoặc xuất bản design thành website. API trả về `view_url`, nhưng quyền chia sẻ công khai có lẽ vẫn phải bật tay.

## Hợp đồng
- **Outcome:**
  - Mỗi đơn, bạn đưa vào nội dung khách (tin nhắn hoặc form) và ảnh, rồi chọn template.
  - Công cụ tự tạo một design mới đã thay đủ chữ và ảnh.
  - Bạn chỉ cần kiểm tra rồi gửi cho khách.
- **Constraints:** dùng gói Teams hiện có. Template gốc không bị sửa. Bạn vẫn thiết kế trên Canva. Không điều khiển trình duyệt để bấm hộ trên Canva.
- **Non-goals:** thiết kế template mới, nhận thanh toán, CRM, tự gửi cho khách, chuyển template sang HTML.
- **Acceptance criteria:**
  1. Mỗi template đang dùng tạo được design mới với đủ trường chữ và ô ảnh từ một đơn mẫu.
  2. Tin nhắn tự do và dữ liệu form đều được chuẩn hóa thành cùng một bộ trường. Trường nào thiếu được báo ra rõ ràng.
  3. Ngày âm lịch được tính đúng.
  4. Mỗi đơn, công cụ trả về link mở design mới trong Canva. Việc xuất file do người dùng tự làm.
  5. Bạn xử lý xong một đơn, kể cả bước kiểm tra, trong khoảng 5 phút.

## Trade-offs
| Hướng | Phụ thuộc vào điều gì | Hỏng đầu tiên khi nào |
|---|---|---|
| **A. Công cụ riêng gọi REST API Autofill, chọn hướng này** | Tính năng gắn nhãn Data field hoạt động được với các phần tử trong template của bạn | Ảnh nằm trong grid hoặc frame lồng nhau không gắn nhãn được. Ngoài ra Canva sẽ áp giới hạn sử dụng trong tương lai. |
| B. Dùng Canva AI Connector trong Claude hoặc ChatGPT | AI tự chọn đúng trường và đúng ảnh qua hội thoại | Kết quả không ổn định, khó kiểm soát ảnh nào vào ô nào, và khó chạy hàng loạt. Phù hợp để thử ngay trong ngày đầu, không nên dùng lâu dài. |
| C. App chạy trong Canva (Apps SDK, hàm `autofillDesign`) | Bạn chấp nhận mở từng design và thao tác trong Canva | Thủ công hơn hướng A mà không có lợi thế nào thêm, vì A đã dùng được với gói Teams. |

**Better approaches:** Hướng A tốt hơn hướng B cũ (app chạy trong Canva). Bằng chứng: Autofill đã mở cho gói Teams và có chế độ `create_from_design`. Khác biệt khi vận hành: chạy hoàn toàn tự động ngoài Canva, không cần mở từng design để thao tác. Chi phí chuyển đổi: bằng không, vì chưa viết dòng code nào.

## Hướng đã chọn: A
1. **Chuẩn bị, làm một lần:**
   - Trong mỗi template, gắn nhãn Data field theo một bộ tên thống nhất: `bride_name`, `groom_name`, `solar_date`, `lunar_date`, `time`, `venue`, `bride_parents`, `groom_parents`, `photo_1..n`.
   - Tạo app trong Developer Portal và bật MFA cho tài khoản.
2. **Đọc nội dung:** AI biến tin nhắn hoặc dữ liệu form thành JSON theo bộ trường của template, gọi `get-design-dataset` để biết template cần những trường nào, rồi báo các trường còn thiếu.
3. **Ảnh:** tải ảnh lên Canva, gợi ý ảnh nào vào ô nào theo hướng dọc/ngang. Bạn xác nhận trước khi chạy.
4. **Tạo design:** gọi `POST /autofills` với `type=create_from_design`, rồi chờ kết quả để lấy link design.
5. **Đầu ra:** trả về link design. Người dùng tự xuất MP4 hoặc chia sẻ link.

## Rủi ro chưa giải quyết
- Chưa kiểm chứng được việc gắn Data field cho ảnh trong grid hoặc frame, vì trang Help Center của Canva chặn truy cập tự động. Chỉ mất khoảng một phút để thử tay trên template thật.
- Chữ dài có thể tràn khung, cần đặt giới hạn độ dài hoặc chỉnh lại template.
- Canva đã thông báo "Usage limits will be introduced in the future". Giới hạn tương lai chưa rõ, nhưng 150 đơn mỗi tháng là mức thấp.
- Phần AI đọc nội dung cần một API key của nhà cung cấp mô hình ngôn ngữ (LLM).

## Bước tiếp theo
Lập kế hoạch bằng `/ak-plan`. Pha 1 là làm thử: gắn nhãn 1 template thiệp và 1 template slide, chạy autofill bằng API với dữ liệu mẫu.
