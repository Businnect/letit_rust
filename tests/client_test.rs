use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use letit::*;

const CREATED: &str = r#"{"public_id":"p1","link":"/post/p1"}"#;
const ROW: &str = r#"{"title":"T","slug":"t","body":"B","category":"GUIDE","summary":"","cover":null,"is_featured":false,"is_unlisted":false,"language":"en","updated_at":null,"author":null,"published_at":"2026-12-01T00:00:00"}"#;

/// One-shot HTTP server: answers once with the given status and body, and sends back the raw request it saw.
fn mock(status: u16, body: String) -> (LetItClient, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = String::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            seen.push_str(&String::from_utf8_lossy(&buffer[..read]));
            if let Some(end) = seen.find("\r\n\r\n") {
                let length = seen[..end]
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                if seen.len() >= end + 4 + length {
                    break;
                }
            }
            if read == 0 {
                break;
            }
        }
        tx.send(seen).unwrap();
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    });
    (LetItClient::new(base, "test-token"), rx)
}

fn logo() -> FilePayload {
    let mut file = FilePayload::new("a.png", b"abc".to_vec());
    file.mime_type = Some("image/png".into());
    file
}

#[tokio::test]
async fn micropost_create_sends_a_form_with_the_token() {
    let (client, rx) = mock(201, CREATED.into());
    let mut request = CreateMicropostRequest::new("First post");
    request.title = Some("Hello".into());
    let post = client.micropost.create(request).await.unwrap();
    assert_eq!(post.public_id, "p1");
    let seen = rx.recv().unwrap();
    assert!(seen.starts_with("POST /api/v1/client/micropost "));
    assert!(seen.to_lowercase().contains("user-api-token: test-token"));
    for (name, value) in [
        ("title", "Hello"),
        ("body", "First post"),
        ("post_type", "TEXT"),
        ("allow_comments", "true"),
        ("is_draft", "false"),
    ] {
        assert!(seen.contains(&format!("name=\"{name}\"\r\n\r\n{value}\r\n")));
    }
}

#[tokio::test]
async fn micropost_create_sends_a_file() {
    let (client, rx) = mock(201, CREATED.into());
    let mut request = CreateMicropostRequest::new("Nice");
    request.post_type = PostType::Media;
    request.file = Some(logo());
    client.micropost.create(request).await.unwrap();
    assert!(rx
        .recv()
        .unwrap()
        .contains("name=\"file\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\nabc\r\n"));
}

#[tokio::test]
async fn micropost_delete_and_vote_name_the_post_in_the_body() {
    let (client, rx) = mock(204, String::new());
    client.micropost.delete("p1").await.unwrap();
    let seen = rx.recv().unwrap();
    assert!(seen.starts_with("DELETE /api/v1/client/micropost "));
    assert!(seen.ends_with(r#"{"public_id":"p1"}"#));

    let (client, rx) = mock(200, r#"{"user_voted":true}"#.into());
    assert!(client.micropost.vote("p1").await.unwrap().user_voted);
    let seen = rx.recv().unwrap();
    assert!(seen.starts_with("PATCH /api/v1/client/micropost/vote "));
    assert!(seen.ends_with(r#"{"public_id":"p1"}"#));
}

#[tokio::test]
async fn job_create_and_delete() {
    let (client, rx) = mock(201, r#"{"slug":"dev-acme"}"#.into());
    let mut request = CreateJobWithCompanyRequest::new(
        "Acme",
        "Tools",
        "https://acme.example",
        "Dev",
        "Code",
        "By mail",
    );
    request.company_logo = Some(logo());
    request.job_location = JobLocation::Hybrid;
    let job = client.job.create_with_company(request).await.unwrap();
    assert_eq!(job.slug, "dev-acme");
    let seen = rx.recv().unwrap();
    assert!(seen.starts_with("POST /api/v1/client/job "));
    assert!(seen.contains("name=\"company_name\"\r\n\r\nAcme\r\n"));
    assert!(seen.contains("name=\"job_location\"\r\n\r\nHYBRID\r\n"));
    assert!(seen.contains("name=\"company_logo\"; filename=\"a.png\""));

    let (client, rx) = mock(204, String::new());
    client.job.delete("dev-acme").await.unwrap();
    let seen = rx.recv().unwrap();
    assert!(seen.starts_with("DELETE /api/v1/client/job "));
    assert!(seen.ends_with(r#"{"slug":"dev-acme"}"#));
}

#[test]
fn job_values_are_the_ones_the_server_reads() {
    assert_eq!(JobType::FullTime.as_str(), "FULLTIME");
    assert_eq!(JobType::PartTime.as_str(), "PARTTIME");
    assert_eq!(JobCategory::CustomerSupport.as_str(), "CUSTOMERSUPPORT");
    assert_eq!(JobCategory::HumanResource.as_str(), "HUMANRESOURCE");
    assert_eq!(JobCategory::Others.as_str(), "ELSE");
    assert_eq!(
        JobExperienceLevel::NoExperienceRequired.as_str(),
        "NOEXPERIENCEREQUIRED"
    );
    assert_eq!(JobStatus::PendingReview.as_str(), "PENDING_REVIEW");
}

#[tokio::test]
async fn blog_list_and_get() {
    let (client, rx) = mock(
        200,
        format!(r#"{{"list":[{ROW}],"total_list":1,"total_pages":1}}"#),
    );
    let params = ListAdminBlogsParams {
        category: Some("GUIDE".into()),
        limit: Some(5),
        ..Default::default()
    };
    let page = client.blog.list_admin(params).await.unwrap();
    assert_eq!((page.total_list, page.list[0].cover.as_deref()), (1, None));
    assert!(rx
        .recv()
        .unwrap()
        .starts_with("GET /api/v1/client/admin/blog/list?category=GUIDE&limit=5 "));

    let (client, rx) = mock(200, ROW.into());
    let article = client.blog.get_admin("t").await.unwrap().unwrap();
    assert_eq!(article["title"], "T");
    assert!(rx
        .recv()
        .unwrap()
        .starts_with("GET /api/v1/client/admin/blog?slug=t "));

    let (client, _rx) = mock(200, "null".into());
    assert!(client.blog.get_admin("none").await.unwrap().is_none());
}

#[tokio::test]
async fn an_error_carries_the_message_of_the_api() {
    let (client, _rx) = mock(401, r#"{"detail":"USER-API-TOKEN is not valid"}"#.into());
    let error = client.micropost.vote("p1").await.unwrap_err();
    assert_eq!(error.to_string(), "api error: USER-API-TOKEN is not valid");
}

/// Reads one blog page when LETIT_TEST_TOKEN is set, otherwise does nothing.
#[tokio::test]
async fn live_smoke_read_only() {
    let Ok(token) = std::env::var("LETIT_TEST_TOKEN") else {
        return;
    };
    let client = LetItClient::new("https://api.letit.com", token);
    let page = client.blog.list_admin(ListAdminBlogsParams::new()).await;
    assert!(page.unwrap().total_list >= 0);
}
