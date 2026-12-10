use laravel::testing::prelude::*;

#[laravel::test]
async fn the_about_page_renders(app: Application) {
    app.get("/about").await.assert_ok();
}
